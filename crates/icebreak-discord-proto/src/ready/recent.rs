use super::*;

/// The first [`MEMBER_PREVIEW`] ids of a `member_ids_preview`.
pub fn member_preview(ids: &Value) -> Option<Vec<String>> {
    Some(
        ids.as_array()?
            .iter()
            .filter_map(Value::as_str)
            .take(MEMBER_PREVIEW)
            .map(str::to_owned)
            .collect(),
    )
}

impl Recent {
    /// A message object as a thread's newest message; none for one without
    /// an author.
    pub fn of(message: &Value) -> Option<Self> {
        let mut content = message["content"].as_str().unwrap_or_default().to_owned();
        if content.len() > RECENT_TEXT {
            let mut end = RECENT_TEXT;
            while !content.is_char_boundary(end) {
                end -= 1;
            }
            content.truncate(end);
        }
        Some(Self {
            id: snowflake(message["id"].as_str()?),
            author: message["author"]["id"].as_str()?.to_owned(),
            content,
        })
    }
}

/// A snowflake as a number; 0 for none.
pub(super) fn snowflake(id: &str) -> u64 {
    id.parse().unwrap_or_default()
}

/// Thread member flags that choose its notifications.
pub(super) const THREAD_ALL_MESSAGES: u64 = 1 << 1;

pub(super) const THREAD_ONLY_MENTIONS: u64 = 1 << 2;

pub(super) const THREAD_NO_MESSAGES: u64 = 1 << 3;

impl Thread {
    /// Takes this account's thread member object: it's in the thread, and
    /// these are its settings there.
    pub fn join(&mut self, member: &Value) {
        let _ = self.join_changed(member);
    }

    /// Same as [`Self::join`], returning whether anything changed.
    pub fn join_changed(&mut self, member: &Value) -> bool {
        let mute = Mute::read(member);
        let flags = member["flags"].as_u64().unwrap_or_default();
        let level = if flags & THREAD_ALL_MESSAGES != 0 {
            Some(Level::All)
        } else if flags & THREAD_ONLY_MENTIONS != 0 {
            Some(Level::Mentions)
        } else if flags & THREAD_NO_MESSAGES != 0 {
            Some(Level::Nothing)
        } else {
            None
        };
        let changed = !self.joined || self.mute != mute || self.level != level;
        self.joined = true;
        self.mute = mute;
        self.level = level;
        changed
    }

    /// This account left it, or was taken out.
    pub fn leave(&mut self) {
        self.joined = false;
        self.mute = Mute::default();
        self.level = None;
    }

    /// Takes in a message sent in it, which is its newest.
    pub fn sent(&mut self, message: &Value) {
        let _ = self.sent_changed(message);
    }

    /// Same as [`Self::sent`], returning whether anything changed.
    pub fn sent_changed(&mut self, message: &Value) -> bool {
        let Some(recent) = Recent::of(message).filter(|recent| recent.id >= self.last_message)
        else {
            return false;
        };
        let changed = self.last_message != recent.id || self.recent.as_deref() != Some(&recent);
        if changed {
            self.last_message = recent.id;
            self.recent = Some(Arc::new(recent));
        }
        changed
    }

    /// When the thread `id` goes quiet, in Unix milliseconds: its
    /// [`Thread::archive_after`] after its newest message, its start or its
    /// last archiving or opening, whichever came last. Discord's client
    /// stops listing a thread under its channel then, unless it's unread,
    /// mentions this account or is on screen, rather than wait for Discord
    /// to archive it. Never for a thread without an archive duration.
    pub fn quiet_at(&self, id: &str) -> u64 {
        if self.archive_after == 0 {
            return u64::MAX;
        }
        let newest = match self.last_message {
            0 => snowflake(id),
            last => last,
        };
        let newest = (newest >> 22) + crate::message::DISCORD_EPOCH_MS;
        newest.max(self.archive_changed) + u64::from(self.archive_after) * 60_000
    }
}

/// Where a channel or category goes in its server's list: its position,
/// and for a channel moving to another category, that category, none for
/// none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placement {
    pub id: String,
    pub position: i64,
    pub parent: Option<Option<String>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Category {
    pub name: String,
    pub position: i64,
    /// Who may see and manage it, as a channel's overwrites say.
    #[serde(default)]
    pub overwrites: Arc<Vec<Overwrite>>,
}

/// What an account may do in a channel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Access {
    /// Connect to a voice channel, or send in a text channel.
    #[default]
    Join,
    /// Visible but closed: a voice channel shows a lock, as in Discord, and a
    /// text channel can only be read.
    Locked,
    /// Hidden from this account by the server's permissions.
    Hidden,
}

/// Whose messages an account may delete in a channel, as Discord's client
/// offers it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Deletes {
    /// Its own, as in a DM.
    #[default]
    Own,
    /// Anyone's, with Manage Messages.
    Any,
    /// None: the channel is an archived thread it may not open again.
    None,
}

impl Deletes {
    /// Whether `me` may delete `message`: it's theirs, or answers their
    /// command, unless they may delete anyone's; and Discord lets it be
    /// deleted at all.
    pub fn allow(self, message: &crate::message::Message, me: &str) -> bool {
        !message.undeletable
            && match self {
                Deletes::Any => true,
                Deletes::Own => message.author_id == me || message.invoker.as_deref() == Some(me),
                Deletes::None => false,
            }
    }
}

/// Where DMs and group DMs sit in place of a server, as in Discord's links.
pub const PRIVATE: &str = "@me";

/// A DM or group DM.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Private {
    pub id: String,
    pub group: bool,
    /// A group DM's own name, if it was given one.
    pub name: Option<String>,
    /// The address of a group DM's icon, if it has one.
    pub icon: Option<String>,
    /// Everyone in it besides this account.
    pub recipients: Vec<String>,
    /// Who made a group DM, whom its member list crowns.
    pub owner: Option<String>,
    /// A message request: someone outside this account's DMs wrote, and it
    /// waits to be accepted or ignored.
    pub request: bool,
    /// A request Discord thinks is spam.
    pub spam: bool,
}

/// Sorts Discord snowflake ids numerically ascending (falling back to
/// lexicographical order for non-numeric test ids) and removes duplicates.
pub fn sort_snowflakes(ids: &mut Vec<String>) {
    ids.sort_by(|a, b| match (a.parse::<u64>(), b.parse::<u64>()) {
        (Ok(a), Ok(b)) => a.cmp(&b),
        (Ok(_), Err(_)) => std::cmp::Ordering::Less,
        (Err(_), Ok(_)) => std::cmp::Ordering::Greater,
        (Err(_), Err(_)) => a.cmp(b),
    });
    ids.dedup();
}

/// A DM or group DM, or a message request, from a channel object.
pub fn private_channel(channel: &Value) -> Option<Private> {
    let group = match channel["type"].as_u64() {
        Some(DM) => false,
        Some(GROUP_DM) => true,
        _ => return None,
    };
    let spam = channel["is_spam"] == true;
    let id = channel["id"].as_str()?.to_owned();
    // With deduplicated users, READY gives ids and lists the users apart.
    let mut recipients: Vec<String> = match channel["recipient_ids"].as_array() {
        Some(ids) => ids
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
        None => channel["recipients"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|user| user["id"].as_str().map(str::to_owned))
            .collect(),
    };
    sort_snowflakes(&mut recipients);
    Some(Private {
        group,
        name: channel["name"]
            .as_str()
            .filter(|name| !name.is_empty())
            .map(str::to_owned),
        icon: channel["icon"]
            .as_str()
            .filter(|hash| !hash.is_empty())
            .map(|hash| {
                format!(
                    "{}/channel-icons/{id}/{hash}.png?size={PICTURE_SIZE}",
                    cdn()
                )
            }),
        recipients,
        owner: group
            .then(|| channel["owner_id"].as_str().map(str::to_owned))
            .flatten(),
        request: spam || channel["is_message_request"] == true,
        spam,
        id,
    })
}

/// A channel's change to the permissions of one role or member.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Overwrite {
    pub id: String,
    pub member: bool,
    pub allow: u64,
    pub deny: u64,
}
