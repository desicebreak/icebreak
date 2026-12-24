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
                channel_guild: HashMap::new(),
                global_gen: 0,
                guild_gen: HashMap::new(),
                generation: 0,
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
            unreads.learn_channel_in(Some(PRIVATE), channel);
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
        unreads.bump_global();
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

    /// Records which server (or [`PRIVATE`]) owns `channel` so channel-only
    /// updates bump only that server's generation.
    pub fn register_channel(&mut self, guild: &str, channel: &str) {
        if self.channel_guild.get(channel).map(String::as_str) != Some(guild) {
            self.channel_guild
                .insert(channel.to_owned(), guild.to_owned());
        }
    }

    /// Records every channel and thread of `server` in the channel-to-server
    /// index without bumping any generation.
    pub fn register_server(&mut self, server: &Server) {
        for channel in server
            .text_channels
            .iter()
            .chain(&server.voice_channels)
            .chain(server.threads.iter())
        {
            self.register_channel(&server.id, &channel.id);
        }
    }

    pub(super) fn bump_global(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.global_gen = self.global_gen.wrapping_add(1);
    }

    pub(super) fn bump_guild(&mut self, guild: &str) {
        self.generation = self.generation.wrapping_add(1);
        if let Some(generation) = self.guild_gen.get_mut(guild) {
            *generation = generation.wrapping_add(1);
        } else {
            self.guild_gen.insert(guild.to_owned(), 1);
        }
    }

    pub(super) fn bump_channel(&mut self, guild: Option<&str>, channel: &str) {
        if let Some(guild) = guild {
            self.register_channel(guild, channel);
            self.bump_guild(guild);
        } else if let Some(guild) = self.channel_guild.get(channel).cloned() {
            self.bump_guild(&guild);
        } else {
            self.bump_global();
        }
    }

    /// Monotonic counter bumped whenever any unread, read, join, settings, or
    /// default-level state changes.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Generation pair `(global_gen, guild_gen)` for `guild`: unchanged guilds
    /// keep the same pair when another server or DM changes.
    pub fn guild_generation(&self, guild: &str) -> (u64, u64) {
        (
            self.global_gen,
            self.guild_gen.get(guild).copied().unwrap_or(0),
        )
    }

    pub(super) fn learn_partial_server(&mut self, guild: &Value) {
        let guild_id = guild["id"].as_str();
        let mut changed = false;
        if let Some(updates) = guild.get("partial_updates").filter(|v| v.is_object()) {
            for id in updates["deleted_channel_ids"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                changed |= self.last_messages.remove(id).is_some();
                changed |= self.reads.remove(id).is_some();
                self.channel_guild.remove(id);
            }
            for channel in updates["channels"].as_array().into_iter().flatten() {
                changed |= self.learn_channel_in(guild_id, channel);
            }
        }
        // The unchanged channels that had messages since
        // `highest_last_message_id`, each with its id and newest message:
        // Discord's client takes them as the guild's `channelTimestampUpdates`.
        for channel in guild["channel_updates"].as_array().into_iter().flatten() {
            changed |= self.learn_channel_in(guild_id, channel);
        }
        for thread in guild["threads"].as_array().into_iter().flatten() {
            changed |= self.learn_thread_in(guild_id, thread);
        }
        let level = Level::from(&guild["properties"]["default_message_notifications"])
            .or_else(|| Level::from(&guild["default_message_notifications"]));
        if let (Some(id), Some(level)) = (guild_id, level)
            && self.default_levels.get(id) != Some(&level)
        {
            self.default_levels.insert(id.to_owned(), level);
            changed = true;
        }
        if changed {
            if let Some(id) = guild_id {
                self.bump_guild(id);
            } else {
                self.bump_global();
            }
        }
    }

    /// A channel object's newest message.
    pub fn learn_channel(&mut self, channel: &Value) {
        self.learn_channel_in(None, channel);
    }

    /// A private DM or group DM channel object's newest message.
    pub fn learn_private_channel(&mut self, channel: &Value) {
        self.learn_channel_in(Some(PRIVATE), channel);
    }

    pub(super) fn learn_channel_in(&mut self, guild: Option<&str>, channel: &Value) -> bool {
        let guild = guild
            .or_else(|| channel["guild_id"].as_str())
            .or_else(|| matches!(channel["type"].as_u64(), Some(1 | 3)).then_some(PRIVATE));
        let Some(id) = channel["id"].as_str() else {
            return false;
        };
        if let Some(guild) = guild {
            self.register_channel(guild, id);
        }
        if let Some(last) = snowflake(&channel["last_message_id"]) {
            self.newer_in(guild, id, last)
        } else {
            false
        }
    }

    /// A thread's newest message, and with this account's thread member,
    /// that it read the thread up to when it joined, as a thread it never
    /// opened has no read state.
    pub fn learn_thread(&mut self, thread: &Value) {
        self.learn_thread_in(None, thread);
    }

    /// [`Self::learn_thread`] with an explicit server id.
    pub fn learn_thread_for(&mut self, guild: &str, thread: &Value) {
        self.learn_thread_in(Some(guild), thread);
    }

    pub(super) fn learn_thread_in(&mut self, guild: Option<&str>, thread: &Value) -> bool {
        let guild = guild.or_else(|| thread["guild_id"].as_str());
        let mut changed = self.learn_channel_in(guild, thread);
        if let Some(id) = thread["id"].as_str() {
            if let Some(guild) = guild {
                self.register_channel(guild, id);
            }
            changed |= self.joined_thread_in(guild, id, &thread["member"]);
        }
        changed
    }

    /// This account's thread member in `thread`: it read the thread up to
    /// when it joined, unless it read further.
    pub fn joined_thread(&mut self, thread: &str, member: &Value) {
        self.joined_thread_in(None, thread, member);
    }

    /// [`Self::joined_thread`] with an explicit server id.
    pub fn joined_thread_for(&mut self, guild: &str, thread: &str, member: &Value) {
        self.joined_thread_in(Some(guild), thread, member);
    }

    pub(super) fn joined_thread_in(
        &mut self,
        guild: Option<&str>,
        thread: &str,
        member: &Value,
    ) -> bool {
        if let Some(joined) = member["join_timestamp"].as_str().and_then(iso_ms)
            && !self.reads.contains_key(thread)
        {
            self.reads.insert(
                thread.to_owned(),
                Read {
                    last: snowflake_at(joined),
                    mentions: 0,
                },
            );
            self.bump_channel(guild, thread);
            return true;
        }
        false
    }

    /// A guild object's channels and threads, and its default
    /// notification level.
    pub(super) fn learn_server(&mut self, guild: &Value) -> bool {
        let guild_id = guild["id"].as_str();
        let mut changed = false;
        for channel in guild["channels"].as_array().into_iter().flatten() {
            changed |= self.learn_channel_in(guild_id, channel);
        }
        for thread in guild["threads"].as_array().into_iter().flatten() {
            changed |= self.learn_thread_in(guild_id, thread);
        }
        let level = Level::from(&guild["properties"]["default_message_notifications"])
            .or_else(|| Level::from(&guild["default_message_notifications"]));
        if let (Some(id), Some(level)) = (guild_id, level)
            && self.default_levels.get(id) != Some(&level)
        {
            self.default_levels.insert(id.to_owned(), level);
            self.bump_guild(id);
            changed = true;
        }
        changed
    }

    /// This account's member object in a server, for when it joined.
    pub fn learn_own_member(&mut self, guild: &str, member: &Value) {
        if let Some(joined) = member["joined_at"].as_str().and_then(iso_ms) {
            let at = snowflake_at(joined);
            if self.joined.get(guild) != Some(&at) {
                self.joined.insert(guild.to_owned(), at);
                self.bump_guild(guild);
            }
        }
    }

    /// A server's settings, or with no server, those of DMs.
    pub(super) fn learn_settings(&mut self, value: &Value) -> bool {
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
            self.bump_guild(guild);
            return true;
        }
        false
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

    pub(super) fn newer_in(&mut self, guild: Option<&str>, channel: &str, message: u64) -> bool {
        if let Some(last) = self.last_messages.get_mut(channel) {
            if message > *last {
                *last = message;
                self.bump_channel(guild, channel);
                return true;
            }
            return false;
        }
        self.last_messages.insert(channel.to_owned(), message);
        self.bump_channel(guild, channel);
        true
    }
}
