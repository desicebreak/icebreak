use super::*;

impl Tracker {
    /// Where a call or stream this account is in went, from a server update
    /// that no join or stream waited for: Discord moved it to another server.
    pub(in super::super) fn moved(&self, event: &Event, data: &Value) -> Option<Live> {
        // The endpoint is null while Discord is still allocating a server.
        let (token, endpoint) = (data["token"].as_str()?, data["endpoint"].as_str()?);
        match event {
            Event::VoiceServerUpdate => {
                let guild = data["guild_id"].as_str().unwrap_or(PRIVATE);
                let entry = self.voice.get(guild)?.get(&self.me)?;
                // A DM call's update names its channel instead.
                if (guild == PRIVATE && data["channel_id"] != entry.channel.as_str())
                    || self.elsewhere(entry)
                {
                    return None;
                }
                Some(Live::VoiceMoved {
                    guild: guild.to_owned(),
                    server: VoiceServer {
                        user_id: self.me.clone(),
                        session_id: entry.session.clone()?,
                        token: token.to_owned(),
                        endpoint: endpoint.to_owned(),
                    },
                })
            }
            Event::StreamServerUpdate => {
                let key = data["stream_key"].as_str()?;
                let (guild, _, _) = stream::parse(key)?;
                Some(Live::StreamMoved(StreamServer {
                    stream_key: key.to_owned(),
                    user_id: self.me.clone(),
                    session_id: self.voice_session(guild)?.to_owned(),
                    rtc_server_id: self.streams.get(key)?.clone(),
                    token: token.to_owned(),
                    endpoint: endpoint.to_owned(),
                }))
            }
            _ => None,
        }
    }

    /// The voice channel this account is in, in `guild`.
    pub(in super::super) fn voice_channel(&self, guild: &str) -> Option<&str> {
        self.voice
            .get(guild)?
            .get(&self.me)
            .map(|entry| entry.channel.as_str())
    }

    pub(in super::super) fn voice_session(&self, guild: &str) -> Option<&str> {
        self.voice
            .get(guild)?
            .get(&self.me)
            .and_then(|entry| entry.session.as_deref())
    }

    /// Whether this account's voice state in `guild` belongs to this
    /// session, so that leaving there ends this session's call rather than
    /// another client's.
    pub(in super::super) fn in_voice_here(&self, guild: &str) -> bool {
        self.voice
            .get(guild)
            .and_then(|members| members.get(&self.me))
            .is_some_and(|entry| !self.elsewhere(entry))
    }

    /// Notes when a voice channel's session started, or with none that it
    /// ended; returns whether that changed.
    pub(super) fn voice_start(&mut self, channel: &str, started: Option<u64>) -> bool {
        if self.voice_started.get(channel).copied() == started {
            return false;
        }
        let map = Arc::make_mut(&mut self.voice_started);
        match started {
            Some(started) => map.insert(channel.to_owned(), started),
            None => map.remove(channel),
        };
        true
    }

    /// Whether a voice state of this account is another client's.
    pub(super) fn elsewhere(&self, entry: &VoiceEntry) -> bool {
        self.session.is_some() && entry.session.is_some() && entry.session != self.session
    }

    /// The voice states of each server of READY's or READY_SUPPLEMENTAL's
    /// `guilds`.
    pub(super) fn guild_voice_states(&mut self, event: &Event, guilds: &Value) {
        for guild in guilds.as_array().into_iter().flatten() {
            let (Some(id), Some(states)) = (guild["id"].as_str(), guild["voice_states"].as_array())
            else {
                continue;
            };
            tracing::debug!(
                target: VOICE_PRESENCE,
                guild = id,
                states = states.len(),
                "{}",
                event.name()
            );
            for state in states {
                self.voice_state(id, state, event);
            }
        }
    }

    /// Applies a voice state `event` gave, logging who joined, moved or left;
    /// returns whether the stored voice state changed.
    pub(super) fn voice_state(&mut self, guild: &str, state: &Value, event: &Event) -> bool {
        let Some(user) = state["user_id"].as_str() else {
            return false;
        };
        match state["channel_id"].as_str() {
            Some(channel) => {
                let flag = |name: &str| state[name].as_bool().unwrap_or(false);
                let session = state["session_id"].as_str();
                let muted = flag("self_mute");
                let deafened = flag("self_deaf");
                let server_muted = flag("mute");
                let speaking_blocked = flag("suppress");
                let server_deafened = flag("deaf");
                let streaming = flag("self_stream");
                let video = flag("self_video");
                let existing = self.voice.get(guild).and_then(|members| members.get(user));
                if let Some(entry) = existing
                    && entry.channel == channel
                    && entry.session.as_deref() == session
                    && entry.muted == muted
                    && entry.deafened == deafened
                    && entry.server_muted == server_muted
                    && entry.speaking_blocked == speaking_blocked
                    && entry.server_deafened == server_deafened
                    && entry.streaming == streaming
                    && entry.video == video
                {
                    return false;
                }
                let was = existing.map(|entry| entry.channel.as_str());
                // Only a voice state that comes as they join says when they
                // did; READY and GUILD_CREATE list those already there.
                let joined = if was == Some(channel) {
                    existing.and_then(|entry| entry.joined)
                } else if matches!(event, Event::VoiceStateUpdate) {
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .ok()
                        .map(|now| now.as_secs())
                } else {
                    None
                };
                if was != Some(channel) {
                    tracing::debug!(
                        target: VOICE_PRESENCE,
                        guild,
                        channel,
                        user,
                        from = event.name(),
                        "{}",
                        if was.is_some() { "moved" } else { "joined" }
                    );
                }
                let entry = VoiceEntry {
                    channel: channel.to_owned(),
                    session: session.map(str::to_owned),
                    muted,
                    deafened,
                    server_muted,
                    speaking_blocked,
                    server_deafened,
                    streaming,
                    video,
                    joined,
                };
                let members = match self.voice.get_mut(guild) {
                    Some(members) => members,
                    None => self.voice.entry(guild.to_owned()).or_default(),
                };
                if let Some(slot) = members.get_mut(user) {
                    *slot = entry;
                } else {
                    members.insert(user.to_owned(), entry);
                }
                self.voice_gen = self.voice_gen.wrapping_add(1);
                true
            }
            None => self.voice_left(guild, user, event),
        }
    }

    pub(super) fn voice_left(&mut self, guild: &str, user: &str, event: &Event) -> bool {
        let left = self.voice.get_mut(guild).and_then(|members| {
            let removed = members.remove(user)?;
            Some((removed, members.is_empty()))
        });
        match left {
            Some((entry, empty)) => {
                if empty {
                    self.voice.remove(guild);
                }
                self.voice_gen = self.voice_gen.wrapping_add(1);
                tracing::debug!(
                    target: VOICE_PRESENCE,
                    guild,
                    channel = entry.channel.as_str(),
                    user,
                    from = event.name(),
                    "left"
                );
                true
            }
            None => {
                tracing::debug!(
                    target: VOICE_PRESENCE,
                    guild,
                    channel = None::<&str>,
                    user,
                    from = event.name(),
                    "left, not known in voice"
                );
                false
            }
        }
    }

    /// Who the voice server of this account's call says is connected, or
    /// none once the call ends; returns whether it changed.
    pub(in super::super) fn hear(&mut self, heard: Option<Heard>) -> bool {
        if self.heard == heard {
            return false;
        }
        self.heard = heard;
        self.voice_gen = self.voice_gen.wrapping_add(1);
        true
    }

    pub(super) fn learn_user(&self, user: &Value) {
        self.write_names().learn_user(user);
    }

    /// Adds a DM or group DM from a channel object, learning the users it
    /// carries; returns whether the DM list changed.
    pub(super) fn put_private(&mut self, channel: &Value) -> bool {
        let Some(mut private) = ready::private_channel(channel) else {
            return false;
        };
        private.recipients.retain(|id| id != &self.me);
        for user in channel["recipients"].as_array().into_iter().flatten() {
            self.learn_user(user);
        }
        let unchanged = self.private.iter().any(|known| known == &private);
        if unchanged {
            return false;
        }
        let replaced = self
            .private
            .iter()
            .position(|known| known.id == private.id)
            .map(|at| self.private.remove(at));
        for user in &private.recipients {
            self.private_users.insert(user.clone());
        }
        self.private.push(private);
        if replaced.is_some() {
            self.rebuild_private_users();
        }
        true
    }

    /// Updates an existing DM or group DM on `CHANNEL_UPDATE` without letting
    /// its `recipients` list overwrite membership: Discord builds a group DM's
    /// `CHANNEL_UPDATE` payload from the acting user's view (omitting that user
    /// from `recipients` and including this account instead), while membership
    /// changes come through `CHANNEL_RECIPIENT_ADD` / `_REMOVE`.
    pub(super) fn update_private(&mut self, channel: &Value) -> bool {
        let Some(mut updated) = ready::private_channel(channel) else {
            return false;
        };
        updated.recipients.retain(|id| id != &self.me);
        for user in channel["recipients"].as_array().into_iter().flatten() {
            self.learn_user(user);
        }
        if let Some(known) = self.private.iter_mut().find(|known| known.id == updated.id) {
            let mut changed = known.name != updated.name
                || known.icon != updated.icon
                || known.owner != updated.owner
                || known.request != updated.request
                || known.spam != updated.spam;
            known.name = updated.name;
            known.icon = updated.icon;
            known.owner = updated.owner;
            known.request = updated.request;
            known.spam = updated.spam;
            if known.recipients.is_empty() && !updated.recipients.is_empty() {
                for user in &updated.recipients {
                    self.private_users.insert(user.clone());
                }
                known.recipients = updated.recipients;
                changed = true;
            }
            changed
        } else {
            for user in &updated.recipients {
                self.private_users.insert(user.clone());
            }
            self.private.push(updated);
            true
        }
    }

    pub(super) fn rebuild_private_users(&mut self) {
        self.private_users.clear();
        for private in &self.private {
            for user in &private.recipients {
                self.private_users.insert(user.clone());
            }
        }
    }

    /// Whether the snapshot shows `user`'s presence: the DM list shows
    /// each person in a DM or group DM, and the friends list each friend.
    pub(super) fn shows_presence(&self, user: Option<&str>) -> bool {
        user.is_some_and(|user| self.friend_set.contains(user) || self.private_users.contains(user))
    }

    /// Whether `user` is in a DM or group DM with this account.
    pub(super) fn in_private(&self, user: &str) -> bool {
        self.private_users.contains(user)
    }

    /// Message requests whose latest message is neither known nor asked
    /// for, which count as asked for now. Previews of what's no longer a
    /// request go.
    pub(in super::super) fn previews_wanted(&mut self) -> Vec<String> {
        let requests: HashSet<&str> = self
            .private
            .iter()
            .filter(|private| private.request)
            .map(|private| private.id.as_str())
            .collect();
        self.previews.retain(|id, _| requests.contains(id.as_str()));
        let wanted: Vec<String> = requests
            .into_iter()
            .filter(|id| !self.previews.contains_key(*id) && !self.previews_asked.contains(*id))
            .map(str::to_owned)
            .collect();
        self.previews_asked.extend(wanted.iter().cloned());
        wanted
    }

    /// Takes in Discord's supplemental data for message requests,
    /// `[{channel_id, message_preview}]`; returns whether a preview changed.
    pub(in super::super) fn put_previews(&mut self, found: &Value) -> bool {
        let mut changed = false;
        for entry in found.as_array().into_iter().flatten() {
            if let Some(message) = icebreak_discord_proto::message::parse(&entry["message_preview"])
            {
                changed |= self.preview(&message);
            }
        }
        changed
    }

    /// Keeps a message in a message request as its preview, unless a newer
    /// one is; returns whether the preview changed.
    pub(in super::super) fn preview(&mut self, message: &Message) -> bool {
        let channel = &message.channel_id;
        if !self
            .private
            .iter()
            .any(|private| private.id == *channel && private.request)
        {
            return false;
        }
        if self
            .previews
            .get(channel)
            .is_some_and(|known| known.id.parse::<u64>().ok() > message.id.parse().ok())
        {
            return false;
        }
        let text = self
            .names
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .render(None, &message.content);
        let preview = Preview {
            id: message.id.clone(),
            text,
            files: message.attachments.len(),
        };
        self.previews.insert(channel.clone(), preview.clone()) != Some(preview)
    }

    /// A message request's preview was deleted: it's asked for again.
    pub(in super::super) fn unpreview(&mut self, channel: &str, id: &str) -> bool {
        if !self
            .previews
            .get(channel)
            .is_some_and(|known| known.id == id)
        {
            return false;
        }
        self.previews.remove(channel);
        self.previews_asked.remove(channel);
        true
    }

    /// Learns someone's presence; returns whether it changed.
    pub(super) fn presence(&mut self, user: Option<&str>, data: &Value) -> bool {
        let Some(user) = user else {
            return false;
        };
        self.platforms(user, data);
        self.presence_known(user, data)
    }

    /// Stores someone's presence after platforms have already been updated;
    /// parses `activities` once and avoids allocating the key when unchanged.
    pub(super) fn presence_known(&mut self, user: &str, data: &Value) -> bool {
        let (activity, activities) = member_list::parse_activities(&data["activities"]);
        let presence = Known {
            presence: Presence::parse(data),
            activity,
            activities,
        };
        if self.presences.get(user) == Some(&presence) {
            return false;
        }
        self.presences.insert(user.to_owned(), presence);
        true
    }

    /// Learns where someone is signed in from a presence, writing the names
    /// only when it moved: a big server sends presences all the time.
    pub(super) fn platforms(&self, user: &str, presence: &Value) {
        let platforms =
            icebreak_discord_proto::message::Platforms::parse(&presence["client_status"]);
        if self.read_names().platforms(user).unwrap_or_default() != platforms {
            self.write_names()
                .learn_platforms(user, &presence["client_status"]);
        }
    }

    /// A group DM's members by name, as Discord lists them.
    pub(in super::super) fn group_members(&self, channel: &str) -> Option<Vec<ListedMember>> {
        let group = self
            .private
            .iter()
            .find(|private| private.id == channel && private.group)?;
        let names = self
            .names
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let people = std::iter::once(&self.me).chain(&group.recipients);
        let heading = format!("Members — {}", group.recipients.len() + 1);
        let mut members: Vec<_> = people
            .map(|user| {
                // MemberLists gives this account its own presence.
                let known = self.presences.get(user).cloned().unwrap_or_default();
                ListedMember {
                    user_id: user.clone(),
                    bot: names.is_bot(user),
                    name: names.user_name(user).unwrap_or("Discord user").to_owned(),
                    username: names.username(user).map(str::to_owned),
                    avatar: names.avatar(None, user),
                    decoration: names.decoration(None, user),
                    nameplate: names.nameplate(None, user),
                    style: names.style(None, user),
                    group: heading.clone(),
                    tag: names.server_tag(user).cloned(),
                    presence: known.presence,
                    color: None,
                    activity: known.activity,
                    activities: known.activities,
                    roles: Arc::default(),
                    timed_out_until: None,
                    group_icon: None,
                    role_icon: None,
                    boosting_since: None,
                    color_end: None,
                }
            })
            .collect();
        members.sort_by(|a, b| {
            cmp_ignore_case(&a.name, &b.name).then_with(|| a.user_id.cmp(&b.user_id))
        });
        Some(members)
    }

    /// Whether a new message should notify this account. Message requests and
    /// spam don't, and nothing does while its status is Do Not Disturb.
    pub(in super::super) fn notifies(&self, message: &Value) -> bool {
        if self.status == DO_NOT_DISTURB {
            return false;
        }
        let channel = message["channel_id"].as_str().unwrap_or_default();
        let server = message["guild_id"]
            .as_str()
            .and_then(|guild| self.servers.iter().find(|server| server.id == guild));
        let known = server.and_then(|server| server.channel(channel));
        let thread = known.and_then(|known| known.thread.as_deref());
        // A thread notifies as its channel does, unless it says otherwise.
        let place = match (thread, known) {
            (Some(_), Some(known)) => known.parent.as_deref().unwrap_or(channel),
            _ => channel,
        };
        let category = server
            .and_then(|server| server.channel(place))
            .filter(|known| known.thread.is_none())
            .and_then(|known| known.parent.as_deref());
        let author = message["author"]["id"].as_str().unwrap_or_default();
        let unwanted = self
            .blocked
            .iter()
            .chain(&self.ignored)
            .any(|id| id == author)
            || self
                .private
                .iter()
                .any(|private| private.id == channel && (private.request || private.spam));
        !unwanted
            && self
                .unreads
                .notifies(message, &self.me, &self.my_roles, place, category, thread)
    }
}
