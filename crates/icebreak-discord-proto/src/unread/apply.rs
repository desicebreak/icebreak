use super::*;

impl Unreads {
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
                self.register_channel(guild, channel);
                let before = self.state(guild, channel);
                self.newer_in(Some(guild), channel, id);
                if data["author"]["id"] == me {
                    // Sending reads the channel.
                    let read = Read {
                        last: id,
                        mentions: 0,
                    };
                    if self.reads.get(channel).copied() != Some(read) {
                        self.reads.insert(channel.to_owned(), read);
                        self.bump_guild(guild);
                    }
                } else if guild == PRIVATE || self.mentions_me(guild, data, me, roles.get(guild)) {
                    // Every message in a DM counts as a mention, as in Discord.
                    self.read(guild, channel).mentions += 1;
                    self.bump_guild(guild);
                }
                before != self.state(guild, channel)
            }
            Event::MessageAck => {
                let (Some(channel), Some(id)) =
                    (data["channel_id"].as_str(), snowflake(&data["message_id"]))
                else {
                    return false;
                };
                let next = Read {
                    last: id,
                    mentions: data["mention_count"].as_u64().unwrap_or_default(),
                };
                if self.reads.get(channel).copied() == Some(next) {
                    return false;
                }
                self.reads.insert(channel.to_owned(), next);
                self.bump_channel(data["guild_id"].as_str(), channel);
                true
            }
            Event::ChannelCreate | Event::ChannelUpdate => self.learn_channel_in(None, data),
            Event::ThreadCreate | Event::ThreadUpdate => {
                let guild = data["guild_id"].as_str();
                let mut changed = self.learn_thread_in(guild, data);
                // A new post is a forum's newest message, as Discord counts
                // it; elsewhere the notice in the channel comes after.
                if data["newly_created"] == true
                    && let (Some(parent), Some(id)) =
                        (data["parent_id"].as_str(), snowflake(&data["id"]))
                {
                    changed |= self.newer_in(guild, parent, id);
                }
                changed
            }
            Event::ThreadListSync => {
                let guild = data["guild_id"].as_str();
                let mut changed = false;
                for thread in data["threads"].as_array().into_iter().flatten() {
                    changed |= self.learn_channel_in(guild, thread);
                }
                for member in data["members"].as_array().into_iter().flatten() {
                    if let Some(thread) = member["id"].as_str() {
                        changed |= self.joined_thread_in(guild, thread, member);
                    }
                }
                changed
            }
            Event::ThreadMemberUpdate => data["id"].as_str().is_some_and(|thread| {
                self.joined_thread_in(data["guild_id"].as_str(), thread, data)
            }),
            Event::GuildCreate => self.learn_server(data),
            Event::UserGuildSettingsUpdate => self.learn_settings(data),
            // Large servers send these instead of messages until subscribed.
            Event::PassiveUpdateV1 | Event::PassiveUpdateV2 => {
                let guild = data["guild_id"].as_str();
                let channels = data["channels"]
                    .as_array()
                    .or_else(|| data["updated_channels"].as_array());
                let mut changed = false;
                for channel in channels.into_iter().flatten() {
                    changed |= self.learn_channel_in(guild, channel);
                }
                changed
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
        self.register_channel(guild, channel);
        self.bump_guild(guild);
        Some(last.to_string())
    }

    /// Marks a channel unread after `last`, with `mentions` of the messages
    /// after it calling on this account, as Mark Unread does.
    pub fn mark_unread(&mut self, channel: &str, last: u64, mentions: u64) {
        let next = Read { last, mentions };
        if self.reads.get(channel).copied() != Some(next) {
            self.reads.insert(channel.to_owned(), next);
            self.bump_channel(None, channel);
        }
    }

    /// Whether the notification settings keep @everyone and @here, and role
    /// mentions, from calling on this account in a server.
    pub fn suppressed(&self, guild: &str) -> (bool, bool) {
        self.settings.get(guild).map_or((false, false), |settings| {
            (settings.suppress_everyone, settings.suppress_roles)
        })
    }

    /// Whether a server is muted in the notification settings.
    pub fn server_muted(&self, guild: &str) -> bool {
        self.server_muted_at(guild, now())
    }

    /// Whether a server is muted in the notification settings at `now` ms.
    pub fn server_muted_at(&self, guild: &str, now: u64) -> bool {
        self.settings
            .get(guild)
            .is_some_and(|settings| settings.mute.active(now))
    }

    /// A server's text channel's muted, unread and mention state, for an
    /// account with `access` to it, as a snapshot marks it.
    pub fn channel(&self, guild: &str, channel: &Channel, access: Access) -> (bool, bool, u64) {
        self.channel_at(guild, channel, access, now())
    }

    /// A server's text channel's muted, unread and mention state at `now` ms.
    pub fn channel_at(
        &self,
        guild: &str,
        channel: &Channel,
        access: Access,
        now: u64,
    ) -> (bool, bool, u64) {
        let settings = self.settings.get(guild);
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
        self.private_marks_at(id, now())
    }

    /// Whether a DM is muted and unread at `now` ms, its mentions, and the
    /// last message read.
    pub fn private_marks_at(&self, id: &str, now: u64) -> (bool, bool, u64, u64) {
        let muted = self
            .settings
            .get(PRIVATE)
            .is_some_and(|settings| settings.channel_muted(id, now));
        let (unread, mentions) = self.state(PRIVATE, id);
        (
            muted,
            unread && !muted,
            if muted { 0 } else { mentions },
            self.last_read(PRIVATE, id),
        )
    }
}
