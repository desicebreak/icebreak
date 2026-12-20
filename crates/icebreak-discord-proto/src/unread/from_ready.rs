use super::*;

impl Unreads {
    pub fn from_ready(ready: &Value) -> Self {
        Self::from_ready_with_cache(ready, None)
    }

    /// Builds unread state from `ready`, filling in what a partial READY
    /// leaves out from `cached`.
    pub fn from_ready_with_cache(ready: &Value, cached: Option<&SavedUnreads>) -> Self {
        let mut unreads = match cached {
            Some(saved) => Self {
                last_messages: saved.last_messages.clone(),
                reads: saved.reads.clone(),
                joined: saved.joined.clone(),
                settings: saved
                    .settings
                    .iter()
                    .map(|(k, v)| (k.clone(), Arc::new(v.clone())))
                    .collect(),
                default_levels: saved.default_levels.clone(),
            },
            None => Self::default(),
        };
        // Before the guilds, whose joined threads count as read up to when
        // this account joined them.
        if ready["read_state"]["partial"].as_bool() != Some(true) {
            unreads.reads.clear();
        }
        for guild in ready["guilds"].as_array().into_iter().flatten() {
            if guild["data_mode"].as_str() == Some("partial") {
                unreads.learn_partial_server(guild);
            } else {
                unreads.learn_server(guild);
            }
        }
        for channel in ready["private_channels"].as_array().into_iter().flatten() {
            unreads.learn_channel(channel);
        }
        for read in entries(&ready["read_state"]) {
            // Other read state types track features, not messages.
            if read["read_state_type"].as_u64().unwrap_or(0) != 0 {
                continue;
            }
            if let Some(channel) = read["id"].as_str() {
                unreads.reads.insert(
                    channel.to_owned(),
                    Read {
                        last: snowflake(&read["last_message_id"]).unwrap_or_default(),
                        mentions: read["mention_count"].as_u64().unwrap_or_default(),
                    },
                );
            }
        }
        if ready["user_guild_settings"]["partial"].as_bool() != Some(true) {
            unreads.settings.clear();
        }
        for settings in entries(&ready["user_guild_settings"]) {
            unreads.learn_settings(settings);
        }
        unreads
    }

    /// Snapshot of unread state to keep beside `ClientState` on disk.
    pub fn save(&self) -> SavedUnreads {
        SavedUnreads {
            last_messages: self.last_messages.clone(),
            reads: self.reads.clone(),
            joined: self.joined.clone(),
            settings: self
                .settings
                .iter()
                .map(|(k, v)| (k.clone(), (**v).clone()))
                .collect(),
            default_levels: self.default_levels.clone(),
        }
    }

    /// Highest known channel `last_message_id`, for `client_state.highest_last_message_id`.
    pub fn highest_last_message_id(&self) -> u64 {
        self.last_messages.values().copied().max().unwrap_or(0)
    }

    pub(super) fn learn_partial_server(&mut self, guild: &Value) {
        if let Some(updates) = guild.get("partial_updates").filter(|v| v.is_object()) {
            for id in updates["deleted_channel_ids"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                self.last_messages.remove(id);
                self.reads.remove(id);
            }
            for channel in updates["channels"].as_array().into_iter().flatten() {
                self.learn_channel(channel);
            }
        }
        // The unchanged channels that had messages since
        // `highest_last_message_id`, each with its id and newest message:
        // Discord's client takes them as the guild's `channelTimestampUpdates`.
        for channel in guild["channel_updates"].as_array().into_iter().flatten() {
            self.learn_channel(channel);
        }
        for thread in guild["threads"].as_array().into_iter().flatten() {
            self.learn_thread(thread);
        }
        let level = Level::from(&guild["properties"]["default_message_notifications"])
            .or_else(|| Level::from(&guild["default_message_notifications"]));
        if let (Some(id), Some(level)) = (guild["id"].as_str(), level) {
            self.default_levels.insert(id.to_owned(), level);
        }
    }

    /// A channel object's newest message.
    pub fn learn_channel(&mut self, channel: &Value) {
        if let (Some(id), Some(last)) = (
            channel["id"].as_str(),
            snowflake(&channel["last_message_id"]),
        ) {
            self.newer(id, last);
        }
    }

    /// A thread's newest message, and with this account's thread member,
    /// that it read the thread up to when it joined, as a thread it never
    /// opened has no read state.
    pub fn learn_thread(&mut self, thread: &Value) {
        self.learn_channel(thread);
        if let Some(id) = thread["id"].as_str() {
            self.joined_thread(id, &thread["member"]);
        }
    }

    /// This account's thread member in `thread`: it read the thread up to
    /// when it joined, unless it read further.
    pub fn joined_thread(&mut self, thread: &str, member: &Value) {
        if let Some(joined) = member["join_timestamp"].as_str().and_then(iso_ms) {
            self.reads.entry(thread.to_owned()).or_insert(Read {
                last: snowflake_at(joined),
                mentions: 0,
            });
        }
    }

    /// A guild object's channels and threads, and its default
    /// notification level.
    pub(super) fn learn_server(&mut self, guild: &Value) {
        for channel in guild["channels"].as_array().into_iter().flatten() {
            self.learn_channel(channel);
        }
        for thread in guild["threads"].as_array().into_iter().flatten() {
            self.learn_thread(thread);
        }
        let level = Level::from(&guild["properties"]["default_message_notifications"])
            .or_else(|| Level::from(&guild["default_message_notifications"]));
        if let (Some(id), Some(level)) = (guild["id"].as_str(), level) {
            self.default_levels.insert(id.to_owned(), level);
        }
    }

    /// This account's member object in a server, for when it joined.
    pub fn learn_own_member(&mut self, guild: &str, member: &Value) {
        if let Some(joined) = member["joined_at"].as_str().and_then(iso_ms) {
            self.joined.insert(guild.to_owned(), snowflake_at(joined));
        }
    }

    /// A server's settings, or with no server, those of DMs.
    pub(super) fn learn_settings(&mut self, value: &Value) {
        let guild = value["guild_id"].as_str().unwrap_or(PRIVATE);
        let settings = Notifications::read(value);
        // Discord sends the settings again with the read state; what didn't
        // change stays shared.
        if self
            .settings
            .get(guild)
            .is_none_or(|known| **known != settings)
        {
            self.settings.insert(guild.to_owned(), Arc::new(settings));
        }
    }

    /// This account's notification settings for a server, or with
    /// [`PRIVATE`] its DMs; none until Discord sends them.
    pub fn settings(&self, guild: &str) -> Option<&Arc<Notifications>> {
        self.settings.get(guild)
    }

    /// The soonest end of a mute in force, in Unix milliseconds, when what
    /// shows muted changes by itself.
    pub fn next_mute_end(&self) -> Option<u64> {
        let now = now();
        self.settings
            .values()
            .filter_map(|settings| settings.next_end(now))
            .min()
    }

    pub(super) fn newer(&mut self, channel: &str, message: u64) {
        let last = self.last_messages.entry(channel.to_owned()).or_default();
        *last = (*last).max(message);
    }

    /// Applies a gateway event; returns whether unread state may have changed.
    /// `roles` gives this account's roles by server, for role mentions.
    pub fn apply(
        &mut self,
        event: &Event,
        data: &Value,
        me: &str,
        roles: &HashMap<String, Vec<String>>,
    ) -> bool {
        match event {
            // An answer only this account sees isn't in the channel's
            // history, so it's neither unread nor read up to.
            Event::MessageCreate
                if data["flags"].as_u64().unwrap_or_default() & crate::message::EPHEMERAL != 0 =>
            {
                false
            }
            Event::MessageCreate => {
                let (Some(channel), Some(id)) =
                    (data["channel_id"].as_str(), snowflake(&data["id"]))
                else {
                    return false;
                };
                let guild = data["guild_id"].as_str().unwrap_or(PRIVATE);
                let before = self.state(guild, channel);
                self.newer(channel, id);
                if data["author"]["id"] == me {
                    // Sending reads the channel.
                    self.reads.insert(
                        channel.to_owned(),
                        Read {
                            last: id,
                            mentions: 0,
                        },
                    );
                } else if guild == PRIVATE || self.mentions_me(guild, data, me, roles.get(guild)) {
                    // Every message in a DM counts as a mention, as in Discord.
                    self.read(guild, channel).mentions += 1;
                }
                before != self.state(guild, channel)
            }
            Event::MessageAck => {
                let (Some(channel), Some(id)) =
                    (data["channel_id"].as_str(), snowflake(&data["message_id"]))
                else {
                    return false;
                };
                self.reads.insert(
                    channel.to_owned(),
                    Read {
                        last: id,
                        mentions: data["mention_count"].as_u64().unwrap_or_default(),
                    },
                );
                true
            }
            Event::ChannelCreate | Event::ChannelUpdate => {
                self.learn_channel(data);
                true
            }
            Event::ThreadCreate | Event::ThreadUpdate => {
                self.learn_thread(data);
                // A new post is a forum's newest message, as Discord counts
                // it; elsewhere the notice in the channel comes after.
                if data["newly_created"] == true
                    && let (Some(parent), Some(id)) =
                        (data["parent_id"].as_str(), snowflake(&data["id"]))
                {
                    self.newer(parent, id);
                }
                true
            }
            Event::ThreadListSync => {
                for thread in data["threads"].as_array().into_iter().flatten() {
                    self.learn_channel(thread);
                }
                for member in data["members"].as_array().into_iter().flatten() {
                    if let Some(thread) = member["id"].as_str() {
                        self.joined_thread(thread, member);
                    }
                }
                true
            }
            Event::ThreadMemberUpdate => {
                if let Some(thread) = data["id"].as_str() {
                    self.joined_thread(thread, data);
                }
                true
            }
            Event::GuildCreate => {
                self.learn_server(data);
                true
            }
            Event::UserGuildSettingsUpdate => {
                self.learn_settings(data);
                true
            }
            // Large servers send these instead of messages until subscribed.
            Event::PassiveUpdateV1 | Event::PassiveUpdateV2 => {
                let channels = data["channels"]
                    .as_array()
                    .or_else(|| data["updated_channels"].as_array());
                for channel in channels.into_iter().flatten() {
                    self.learn_channel(channel);
                }
                true
            }
            _ => false,
        }
    }

    /// Whether a new message should notify this account, following its notification
    /// settings as Discord's clients do. A DM notifies unless it's muted. In a server,
    /// the channel's level applies, else its category's, the account's for the server,
    /// then the server's default: every message, mentions only, or nothing. Muting a
    /// server, category or channel leaves only mentions. Only written messages notify:
    /// people's messages and replies, and apps' answers to their commands, but not joins,
    /// pins and the like. A thread's message follows `thread`'s own settings, else
    /// those of `place`, its channel, and only mentions notify from one this account
    /// isn't in; any other message's `place` is its channel. `category` is the
    /// channel's.
    pub fn notifies(
        &self,
        message: &Value,
        me: &str,
        roles: &HashMap<String, Vec<String>>,
        place: &str,
        category: Option<&str>,
        thread: Option<&Thread>,
    ) -> bool {
        let kind = message["type"].as_u64().unwrap_or_default();
        if message["author"]["id"] == me || !crate::message::written(kind) {
            return false;
        }
        let Some(channel) = message["channel_id"].as_str() else {
            return false;
        };
        let now = now();
        let Some(guild) = message["guild_id"].as_str() else {
            return !self
                .settings
                .get(PRIVATE)
                .is_some_and(|settings| settings.channel_muted(channel, now));
        };
        if thread.is_some_and(|thread| !thread.joined) {
            return self.mentions_me(guild, message, me, roles.get(guild));
        }
        let settings = self.settings.get(guild);
        let default = self.default_levels.get(guild).copied().unwrap_or_default();
        let level = thread.and_then(|thread| thread.level).unwrap_or_else(|| {
            settings.map_or(default, |settings| settings.level(place, category, default))
        });
        let muted = thread.is_some_and(|thread| thread.mute.active(now))
            || settings.is_some_and(|settings| {
                settings.mute.active(now)
                    || [Some(place), category]
                        .into_iter()
                        .flatten()
                        .any(|place| settings.channel_muted(place, now))
            });
        match level {
            Level::Nothing => false,
            Level::All if !muted => true,
            _ => self.mentions_me(guild, message, me, roles.get(guild)),
        }
    }

    /// Whether a guild message pings this account, respecting its settings.
    pub(super) fn mentions_me(
        &self,
        guild: &str,
        message: &Value,
        me: &str,
        roles: Option<&Vec<String>>,
    ) -> bool {
        let settings = self.settings.get(guild);
        let mentions = message["mentions"].as_array().into_iter().flatten();
        let user = mentions.clone().any(|user| user["id"] == me);
        let everyone = message["mention_everyone"].as_bool().unwrap_or(false)
            && !settings.is_some_and(|settings| settings.suppress_everyone);
        let role = !settings.is_some_and(|settings| settings.suppress_roles)
            && message["mention_roles"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .any(|role| roles.is_some_and(|roles| roles.iter().any(|mine| mine == role)));
        user || everyone || role
    }

    pub(super) fn read(&mut self, guild: &str, channel: &str) -> &mut Read {
        let joined = self.joined.get(guild).copied().unwrap_or_default();
        self.reads.entry(channel.to_owned()).or_insert(Read {
            last: joined,
            mentions: 0,
        })
    }

    /// Whether a channel has unread messages, and how many mention this account.
    pub(super) fn state(&self, guild: &str, channel: &str) -> (bool, u64) {
        let last = self.last_messages.get(channel).copied().unwrap_or_default();
        let read = self.read_state(guild, channel);
        (last > read.last, read.mentions)
    }

    pub(super) fn read_state(&self, guild: &str, channel: &str) -> Read {
        self.reads.get(channel).copied().unwrap_or(Read {
            // Discord keeps a read state for each DM with messages to read,
            // so a DM without one is read.
            last: if guild == PRIVATE {
                self.last_message(channel)
            } else {
                self.joined.get(guild).copied().unwrap_or_default()
            },
            mentions: 0,
        })
    }

    /// The snowflake of the last message this account read in a channel, or 0.
    pub fn last_read(&self, guild: &str, channel: &str) -> u64 {
        self.read_state(guild, channel).last
    }

    /// Whether this account has a read state of its own in a channel: it
    /// opened it, or for a thread, joined it.
    pub fn opened(&self, channel: &str) -> bool {
        self.reads.contains_key(channel)
    }

    /// A channel's newest message, or 0 when none is known.
    pub fn last_message(&self, channel: &str) -> u64 {
        self.last_messages.get(channel).copied().unwrap_or_default()
    }

    /// Marks a channel read up to its newest message. Returns that message's
    /// id when this changed anything, for acknowledging it on Discord.
    pub fn mark_read(&mut self, guild: &str, channel: &str) -> Option<String> {
        let (unread, mentions) = self.state(guild, channel);
        if !unread && mentions == 0 {
            return None;
        }
        let last = self.last_messages.get(channel).copied()?;
        self.reads
            .insert(channel.to_owned(), Read { last, mentions: 0 });
        Some(last.to_string())
    }

    /// Marks a channel unread after `last`, with `mentions` of the messages
    /// after it calling on this account, as Mark Unread does.
    pub fn mark_unread(&mut self, channel: &str, last: u64, mentions: u64) {
        self.reads
            .insert(channel.to_owned(), Read { last, mentions });
    }

    /// Whether the notification settings keep @everyone and @here, and role
    /// mentions, from calling on this account in a server.
    pub fn suppressed(&self, guild: &str) -> (bool, bool) {
        self.settings.get(guild).map_or((false, false), |settings| {
            (settings.suppress_everyone, settings.suppress_roles)
        })
    }
}

impl Unreads {
    /// Whether a server is muted in the notification settings.
    pub fn server_muted(&self, guild: &str) -> bool {
        self.settings
            .get(guild)
            .is_some_and(|settings| settings.mute.active(now()))
    }

    /// A server's text channel's muted, unread and mention state, for an
    /// account with `access` to it, as a snapshot marks it.
    pub fn channel(&self, guild: &str, channel: &Channel, access: Access) -> (bool, bool, u64) {
        let settings = self.settings.get(guild);
        let now = now();
        let channel_muted =
            |id: &str| settings.is_some_and(|settings| settings.channel_muted(id, now));
        // A thread's parent is its channel, and it has a mute of its own.
        let muted = channel_muted(&channel.id)
            || channel.parent.as_deref().is_some_and(channel_muted)
            || channel
                .thread
                .as_ref()
                .is_some_and(|thread| thread.mute.active(now));
        let (unread, mentions) = self.state(guild, &channel.id);
        let readable = access != Access::Hidden;
        (
            muted,
            readable && unread && !muted,
            if readable { mentions } else { 0 },
        )
    }

    /// Whether a DM is muted and unread, its mentions and the last message
    /// read. A muted DM shows neither unread nor mentions, as in Discord.
    pub fn private_marks(&self, id: &str) -> (bool, bool, u64, u64) {
        let muted = self
            .settings
            .get(PRIVATE)
            .is_some_and(|settings| settings.channel_muted(id, now()));
        let (unread, mentions) = self.state(PRIVATE, id);
        (
            muted,
            unread && !muted,
            if muted { 0 } else { mentions },
            self.last_read(PRIVATE, id),
        )
    }
}
