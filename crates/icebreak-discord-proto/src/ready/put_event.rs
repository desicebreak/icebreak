use super::*;

impl Server {
    /// Keeps `event` as a GUILD_SCHEDULED_EVENT_CREATE or _UPDATE gives it, or
    /// forgets it for a delete or one that no longer counts.
    pub fn put_event(&mut self, event: ScheduledEvent, deleted: bool) {
        let events = Arc::make_mut(&mut self.events);
        events.retain(|known| known.id != event.id);
        if !deleted && event.counts() {
            events.push(event);
            events.sort_by(|a, b| a.start.cmp(&b.start));
        }
    }

    /// Who can read `channel`, as Discord's id for its member list, which
    /// channels with the same readers share: `everyone` when @everyone sees
    /// it and no overwrite hides it, else a hash of the overwrites that allow
    /// or deny seeing it. Discord's client works it out the same way.
    pub fn readers(&self, channel: &str) -> String {
        let Some(mut channel) = self.channel(channel) else {
            return format!("channel:{channel}");
        };
        // A thread lists its channel's readers.
        if let Some(parent) = channel.thread.as_ref().and_then(|_| self.parent(channel)) {
            channel = parent;
        }
        // Without the server's roles, @everyone is taken to see channels,
        // as it does on most servers.
        let everyone_sees = self
            .roles
            .get(&self.id)
            .is_none_or(|permissions| permissions & VIEW_CHANNEL != 0);
        let hidden = channel
            .overwrites
            .iter()
            .any(|overwrite| overwrite.deny & VIEW_CHANNEL != 0);
        if everyone_sees && !hidden {
            return "everyone".into();
        }
        let mut readers: Vec<String> = channel
            .overwrites
            .iter()
            .filter_map(|overwrite| {
                if overwrite.allow & VIEW_CHANNEL != 0 {
                    Some(format!("allow:{}", overwrite.id))
                } else if overwrite.deny & VIEW_CHANNEL != 0 {
                    Some(format!("deny:{}", overwrite.id))
                } else {
                    None
                }
            })
            .collect();
        readers.sort();
        murmur3(readers.join(",").as_bytes()).to_string()
    }

    /// Whether `user`, holding `roles`, can see `channel` and connect to it,
    /// or send in it for a text channel. Computed as Discord does: the roles'
    /// permissions, then the channel's overwrites for @everyone, for the roles,
    /// and for the member.
    pub fn access(&self, channel: &Channel, user: &str, roles: &[String]) -> Access {
        // Discord says so itself.
        if channel.obfuscated {
            return Access::Hidden;
        }
        // Without the server's roles there is nothing to decide with.
        if self.roles.is_empty() {
            return Access::Join;
        }
        let permissions = self.channel_permissions(channel, user, roles);
        if let Some(thread) = &channel.thread {
            let manages = permissions & MANAGE_THREADS != 0;
            return if permissions & VIEW_CHANNEL == 0
                || thread.private && !thread.joined && !manages
            {
                Access::Hidden
            } else if permissions & SEND_MESSAGES_IN_THREADS == 0 || thread.locked && !manages {
                Access::Locked
            } else {
                Access::Join
            };
        }
        let act = match channel.channel_type {
            Some(kind) if matches!(kind as u64, GUILD_VOICE | GUILD_STAGE_VOICE) => CONNECT,
            Some(_) => SEND_MESSAGES,
            None if self.text_channels.iter().any(|text| text.id == channel.id) => SEND_MESSAGES,
            None => CONNECT,
        };
        if permissions & VIEW_CHANNEL == 0 {
            Access::Hidden
        } else if permissions & act == 0 {
            Access::Locked
        } else {
            Access::Join
        }
    }

    /// Whether @everyone is kept out of `channel`, which Discord's client
    /// marks with a lock on its icon: the channel's own overwrite for
    /// @everyone denies viewing it, or for a voice or stage channel,
    /// @everyone may not connect to it. Other roles may still be let in.
    pub fn private(&self, channel: &Channel) -> bool {
        let everyone = channel
            .overwrites
            .iter()
            .find(|overwrite| !overwrite.member && overwrite.id == self.id);
        if everyone.is_some_and(|overwrite| overwrite.deny & VIEW_CHANNEL != 0) {
            return true;
        }
        // Without the server's roles, @everyone is taken to connect.
        let Some(base) = self.roles.get(&self.id) else {
            return false;
        };
        let connects =
            everyone.map_or(*base, |overwrite| *base & !overwrite.deny | overwrite.allow);
        if connects & CONNECT != 0 {
            return false;
        }
        match channel.channel_type {
            Some(kind) => matches!(kind as u64, GUILD_VOICE | GUILD_STAGE_VOICE),
            None => self
                .voice_channels
                .iter()
                .any(|voice| voice.id == channel.id),
        }
    }

    /// Whether `user`, holding `roles`, may send in `channel`'s text. A voice
    /// channel's chat asks this apart from [`Self::access`], which is about
    /// connecting to it.
    pub fn may_send(&self, channel: &Channel, user: &str, roles: &[String]) -> bool {
        self.roles.is_empty() || self.channel_permissions(channel, user, roles) & SEND_MESSAGES != 0
    }

    /// Whether `user`, holding `roles`, may attach files in `channel`.
    pub fn may_attach(&self, channel: &Channel, user: &str, roles: &[String]) -> bool {
        self.roles.is_empty()
            || self.channel_permissions(channel, user, roles) & permission::ATTACH_FILES != 0
    }

    /// Whether `user`, holding `roles`, waits out `channel`'s slowmode
    /// between messages, as those who may bypass it don't.
    pub fn slowed(&self, channel: &Channel, user: &str, roles: &[String]) -> bool {
        use permission::{BYPASS_SLOWMODE, MANAGE_CHANNELS, MANAGE_MESSAGES};
        channel.slowmode > 0
            && self.channel_permissions(channel, user, roles)
                & (BYPASS_SLOWMODE | MANAGE_MESSAGES | MANAGE_CHANNELS)
                == 0
    }

    /// Whether `user`, holding `roles`, may forward `channel`'s messages, as
    /// Discord's client allows: the server lets its messages be forwarded,
    /// and they may read the channel's history. Without the server's roles,
    /// only the first is known.
    pub fn forwards_from(&self, channel: &Channel, user: &str, roles: &[String]) -> bool {
        !self.forwarding_disabled
            && (self.roles.is_empty()
                || self.channel_permissions(channel, user, roles)
                    & permission::READ_MESSAGE_HISTORY
                    != 0)
    }

    /// Whose messages `user`, holding `roles`, may delete in `channel`, as
    /// Discord's client decides: anyone's with Manage Messages, and none in
    /// an archived thread that's locked, or that they couldn't open again
    /// by sending in it. Without the server's roles, their own.
    pub fn deletes(&self, channel: &Channel, user: &str, roles: &[String]) -> Deletes {
        let permissions = self.channel_permissions(channel, user, roles);
        let reopens = SEND_MESSAGES | SEND_MESSAGES_IN_THREADS;
        match &channel.thread {
            Some(thread)
                if thread.archived
                    && (thread.locked
                        || !self.roles.is_empty() && permissions & reopens != reopens) =>
            {
                Deletes::None
            }
            _ if permissions & permission::MANAGE_MESSAGES != 0 => Deletes::Any,
            _ => Deletes::Own,
        }
    }

    /// Adds or replaces a channel or thread from a channel object.
    pub fn put_channel(&mut self, channel: &Value) {
        let _ = self.put_channel_changed(channel);
    }

    /// Returns whether applying `channel` via [`Self::put_channel`] would
    /// change anything, without cloning shared `Arc<Server>` state.
    pub fn will_change_channel(&self, channel: &Value) -> bool {
        let Some(id) = channel["id"].as_str() else {
            return false;
        };
        if is_thread(channel) {
            return self.will_change_thread(channel);
        }
        match channel["type"].as_u64() {
            Some(GUILD_TEXT | GUILD_ANNOUNCEMENT | GUILD_FORUM | GUILD_MEDIA) => {
                let Some(parsed) = parse_channel(channel) else {
                    return self.text_channels.iter().any(|known| known.id == id)
                        || self.voice_channels.iter().any(|known| known.id == id)
                        || self.categories.contains_key(id);
                };
                self.voice_channels.iter().any(|known| known.id == id)
                    || self.categories.contains_key(id)
                    || !self.text_channels.iter().any(|known| known == &parsed)
            }
            Some(GUILD_VOICE | GUILD_STAGE_VOICE) => {
                let Some(parsed) = parse_channel(channel) else {
                    return self.text_channels.iter().any(|known| known.id == id)
                        || self.voice_channels.iter().any(|known| known.id == id)
                        || self.categories.contains_key(id);
                };
                self.text_channels.iter().any(|known| known.id == id)
                    || self.categories.contains_key(id)
                    || !self.voice_channels.iter().any(|known| known == &parsed)
            }
            Some(GUILD_CATEGORY) => {
                let category = Category {
                    name: shown_name(channel, obfuscated(channel)),
                    position: channel["position"].as_i64().unwrap_or_default(),
                    overwrites: Arc::new(overwrites(channel)),
                };
                self.text_channels.iter().any(|known| known.id == id)
                    || self.voice_channels.iter().any(|known| known.id == id)
                    || self.categories.get(id) != Some(&category)
            }
            _ => {
                self.text_channels.iter().any(|known| known.id == id)
                    || self.voice_channels.iter().any(|known| known.id == id)
                    || self.categories.contains_key(id)
            }
        }
    }

    /// Adds or replaces a channel or thread, returning whether anything changed.
    pub fn put_channel_changed(&mut self, channel: &Value) -> bool {
        let Some(id) = channel["id"].as_str() else {
            return false;
        };
        if is_thread(channel) {
            return self.put_thread_changed(channel);
        }
        if !self.will_change_channel(channel) {
            return false;
        }
        self.forget(id);
        self.add_channel(channel);
        self.sort_channels();
        true
    }

    /// Adds a channel or category from a channel object, where the lists
    /// end: one not known yet, for [`Self::sort_channels`] to place.
    pub(super) fn add_channel(&mut self, channel: &Value) {
        let Some(id) = channel["id"].as_str() else {
            return;
        };
        match channel["type"].as_u64() {
            // A forum or media channel lists among the text channels, as in
            // Discord's client.
            Some(GUILD_TEXT | GUILD_ANNOUNCEMENT | GUILD_FORUM | GUILD_MEDIA) => {
                if let Some(channel) = parse_channel(channel) {
                    self.text_channels.push(channel);
                }
            }
            Some(GUILD_VOICE | GUILD_STAGE_VOICE) => {
                if let Some(channel) = parse_channel(channel) {
                    self.voice_channels.push(channel);
                }
            }
            Some(GUILD_CATEGORY) => {
                Arc::make_mut(&mut self.categories).insert(
                    id.to_owned(),
                    Category {
                        name: shown_name(channel, obfuscated(channel)),
                        position: channel["position"].as_i64().unwrap_or_default(),
                        overwrites: Arc::new(overwrites(channel)),
                    },
                );
            }
            _ => {}
        }
    }

    /// Puts channels and categories where `placements` say, as the
    /// CHANNEL_UPDATE for each would, and gives where they were.
    pub fn place(&mut self, placements: &[Placement]) -> Vec<Placement> {
        let mut was = Vec::with_capacity(placements.len());
        for placement in placements {
            let id = placement.id.as_str();
            if let Some(channel) = self
                .text_channels
                .iter_mut()
                .chain(&mut self.voice_channels)
                .find(|channel| channel.id == id)
            {
                was.push(Placement {
                    id: id.to_owned(),
                    position: std::mem::replace(&mut channel.position, placement.position),
                    parent: placement
                        .parent
                        .clone()
                        .map(|parent| std::mem::replace(&mut channel.parent, parent)),
                });
            } else if self.categories.contains_key(id)
                && let Some(category) = Arc::make_mut(&mut self.categories).get_mut(id)
            {
                was.push(Placement {
                    id: id.to_owned(),
                    position: std::mem::replace(&mut category.position, placement.position),
                    parent: None,
                });
            }
        }
        self.sort_channels();
        was
    }

    /// Removes a deleted channel, category or thread, and a channel's
    /// threads.
    pub fn remove_channel(&mut self, id: &str) {
        self.forget(id);
        if !self
            .threads
            .iter()
            .any(|thread| thread.id == id || thread.parent.as_deref() == Some(id))
        {
            return;
        }
        Arc::make_mut(&mut self.threads)
            .retain(|thread| thread.id != id && thread.parent.as_deref() != Some(id));
    }

    /// Takes a channel or category out of the lists, leaving its threads.
    pub(super) fn forget(&mut self, id: &str) {
        self.text_channels.retain(|channel| channel.id != id);
        self.voice_channels.retain(|channel| channel.id != id);
        // Only a category's: a snapshot may share them, and they'd be copied.
        if self.categories.contains_key(id) {
            Arc::make_mut(&mut self.categories).remove(id);
        }
    }

    fn merge_thread(&self, value: &Value) -> Option<(Option<usize>, Channel)> {
        let mut thread = parse_thread(value)?;
        let known = self.threads.iter().position(|known| known.id == thread.id);
        if let Some(at) = known
            && let Some(was) = self.threads[at].thread.as_deref()
            && let Some(details) = thread.thread.as_deref_mut()
        {
            if !details.joined {
                details.joined = was.joined;
                details.mute = was.mute;
                details.level = was.level;
            }
            // An update from an older payload doesn't count backwards.
            details.messages = details.messages.max(was.messages);
            if was.last_message >= details.last_message {
                details.last_message = was.last_message;
                details.recent.clone_from(&was.recent);
            }
            if details.member_preview.is_empty() {
                details.member_preview.clone_from(&was.member_preview);
            }
            if details.archive_after == 0 {
                details.archive_after = was.archive_after;
            }
            if details.archive_changed == 0 {
                details.archive_changed = was.archive_changed;
            }
        }
        Some((known, thread))
    }

    /// Returns whether applying `value` via [`Self::put_thread`] would change
    /// anything, without cloning shared `Arc<Server>` state.
    pub fn will_change_thread(&self, value: &Value) -> bool {
        let Some((known, thread)) = self.merge_thread(value) else {
            return false;
        };
        !known.is_some_and(|at| self.threads[at] == thread)
    }

    /// Adds or replaces a thread from a channel object. One without
    /// this account's thread member keeps whether it's in it, as
    /// THREAD_UPDATE leaves the member out.
    pub fn put_thread(&mut self, value: &Value) {
        let _ = self.put_thread_changed(value);
    }

    /// Adds or replaces a thread, returning whether anything changed.
    pub fn put_thread_changed(&mut self, value: &Value) -> bool {
        let Some((known, thread)) = self.merge_thread(value) else {
            return false;
        };
        if known.is_some_and(|at| self.threads[at] == thread) {
            return false;
        }
        let threads = Arc::make_mut(&mut self.threads);
        if let Some(at) = known {
            threads.remove(at);
        }
        // The newest first: a later thread has a larger snowflake.
        let order = |channel: &Channel| std::cmp::Reverse(channel.id.parse::<u64>().unwrap_or(0));
        let at = threads.partition_point(|known| order(known) < order(&thread));
        threads.insert(at, thread);
        true
    }

    /// A known thread, to change.
    pub fn thread_mut(&mut self, id: &str) -> Option<&mut Thread> {
        let at = self.threads.iter().position(|thread| thread.id == id)?;
        Arc::make_mut(&mut self.threads)[at].thread.as_deref_mut()
    }

    /// A text or voice channel, or a thread, by id.
    pub fn channel(&self, id: &str) -> Option<&Channel> {
        self.text_channels
            .iter()
            .chain(&self.voice_channels)
            .chain(self.threads.iter())
            .find(|channel| channel.id == id)
    }

    /// The channel a thread is in.
    pub fn parent(&self, thread: &Channel) -> Option<&Channel> {
        let parent = thread.parent.as_deref()?;
        self.text_channels
            .iter()
            .find(|channel| channel.id == parent)
    }

    /// The channel's category, if it has one this server still lists; a
    /// thread's is its channel's.
    pub fn category(&self, channel: &Channel) -> Option<&Category> {
        let channel = match &channel.thread {
            Some(_) => self.parent(channel)?,
            None => channel,
        };
        self.categories.get(channel.parent.as_ref()?)
    }

    /// Borrowed form of [`Self::category_order`] for allocation-free sorting.
    pub fn category_order_ref<'a>(&self, channel: &'a Channel) -> (bool, i64, &'a str) {
        match self.category(channel) {
            Some(category) => (
                true,
                category.position,
                channel.parent.as_deref().unwrap_or(""),
            ),
            None => (false, 0, ""),
        }
    }

    /// Where a channel's category comes in Discord's order: channels outside
    /// categories first, then each category by position.
    pub fn category_order(&self, channel: &Channel) -> (bool, i64, String) {
        let (has, pos, parent) = self.category_order_ref(channel);
        (has, pos, parent.to_owned())
    }

    /// Discord's order: by category, then by position.
    pub(super) fn sort_channels(&mut self) {
        let text = self.order(&self.text_channels);
        let voice = self.order(&self.voice_channels);
        permute(&mut self.text_channels, text);
        permute(&mut self.voice_channels, voice);
    }

    /// Where each of `channels` was, in Discord's order: the keys borrow
    /// their ids, as [`Self::category_order`]'s copies would cost a large
    /// server two allocations a channel on each sort.
    pub(super) fn order(&self, channels: &[Channel]) -> Vec<usize> {
        let mut keys: Vec<_> = channels
            .iter()
            .enumerate()
            .map(|(at, channel)| {
                // Channels outside categories first, as category_order has it.
                let category = self
                    .category(channel)
                    .map(|category| (category.position, channel.parent.as_deref()));
                (category, channel.position, channel.id.as_str(), at)
            })
            .collect();
        keys.sort_unstable();
        keys.into_iter().map(|(.., at)| at).collect()
    }

    /// A text or voice channel's name, or a thread's.
    pub fn channel_name(&self, id: &str) -> Option<&str> {
        self.channel(id).map(|channel| channel.name.as_str())
    }

    /// What `user`, holding `roles`, may do in the server as a whole: the
    /// @everyone role's permissions and their roles'. The owner and
    /// administrators may do everything.
    pub fn server_permissions(&self, user: &str, roles: &[String]) -> u64 {
        self.timed_out(user, self.role_permissions(user, roles))
    }

    /// What `user`'s roles give them, before a timeout takes it away.
    pub(super) fn role_permissions(&self, user: &str, roles: &[String]) -> u64 {
        if self.owner_id.as_deref() == Some(user) {
            return permission::ALL;
        }
        let mut base = self.roles.get(&self.id).copied().unwrap_or_default();
        for role in roles {
            base |= self.roles.get(role).copied().unwrap_or_default();
        }
        if base & ADMINISTRATOR != 0 {
            return permission::ALL;
        }
        base
    }

    /// What `user`, holding `roles`, may do in `channel`, computed as Discord
    /// does: [`Self::server_permissions`], then the channel's overwrites for
    /// @everyone, for the roles, and for the member.
    /// A thread takes its channel's overwrites.
    pub fn channel_permissions(&self, channel: &Channel, user: &str, roles: &[String]) -> u64 {
        let overwrites = match &channel.thread {
            Some(_) => self
                .parent(channel)
                .map_or(&channel.overwrites, |parent| &parent.overwrites),
            None => &channel.overwrites,
        };
        self.overwritten(overwrites, user, roles)
    }

    /// What `user`, holding `roles`, may do in a category, as
    /// [`Self::channel_permissions`] works it out for a channel; none for
    /// one the server doesn't have.
    pub fn category_permissions(
        &self,
        category: &str,
        user: &str,
        roles: &[String],
    ) -> Option<u64> {
        let category = self.categories.get(category)?;
        Some(self.overwritten(&category.overwrites, user, roles))
    }
}
