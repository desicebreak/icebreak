use super::*;

impl Tracker {
    pub(super) fn apply_servers(&mut self, event: &Event, data: &Value) -> bool {
        match event {
            Event::SessionsReplace => self.sessions(data),
            Event::UserConnectionsUpdate => {
                self.connections_changed += 1;
                true
            }
            Event::ReadySupplemental => {
                // The DMs left out of READY to make it smaller.
                for channel in data["lazy_private_channels"]
                    .as_array()
                    .into_iter()
                    .flatten()
                {
                    self.unreads.learn_channel(channel);
                    self.put_private(channel);
                }
                for presence in data["merged_presences"]["friends"]
                    .as_array()
                    .into_iter()
                    .flatten()
                {
                    self.presence(presence["user_id"].as_str(), presence);
                }
                // Servers' presences, for the people of DMs who aren't
                // friends but share a server, as Discord's DM list shows them.
                for presence in data["merged_presences"]["guilds"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_array)
                    .flatten()
                {
                    let user = presence["user_id"].as_str();
                    if user.is_some_and(|user| self.in_private(user)) {
                        self.presence(user, presence);
                    }
                }
                self.guild_voice_states(event, &data["guilds"]);
                self.learn_members(&data["guilds"], &data["merged_members"]);
                true
            }
            Event::VoiceStateUpdate => {
                match data["guild_id"].as_str() {
                    Some(guild) => {
                        self.learn_member(guild, &data["member"]);
                        self.voice_state(guild, data, event);
                    }
                    // In a DM or group DM call.
                    None => self.voice_state(PRIVATE, data, event),
                }
                true
            }
            // Calls in DMs and group DMs. Discord sends one for each call
            // going on when Icebreak connects, as its capabilities ask.
            Event::CallCreate | Event::CallUpdate => {
                let Some(channel) = data["channel_id"].as_str() else {
                    return false;
                };
                let known = self.calls.contains_key(channel);
                let call = self.calls.entry(channel.to_owned()).or_default();
                // Discord's client names the region only once someone has
                // changed it during the call; until then it is Automatic.
                let region = match data.get("region") {
                    Some(region) => region.as_str().map(Arc::from),
                    None => call.region.clone(),
                };
                call.region_updated = matches!(event, Event::CallUpdate)
                    && known
                    && (call.region_updated || call.region != region);
                call.region = region;
                call.ringing = data["ringing"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|user| user.as_str().map(str::to_owned))
                    .collect();
                for state in data["voice_states"].as_array().into_iter().flatten() {
                    self.voice_state(PRIVATE, state, event);
                }
                true
            }
            Event::CallDelete => {
                let Some(channel) = data["channel_id"].as_str() else {
                    return false;
                };
                self.calls.remove(channel);
                let before = self.voice.len();
                self.voice
                    .retain(|(guild, _), entry| guild != PRIVATE || entry.channel != channel);
                tracing::debug!(
                    target: VOICE_PRESENCE,
                    channel,
                    removed = before - self.voice.len(),
                    "CALL_DELETE"
                );
                true
            }
            Event::GuildCreate => {
                let Some(server) = ready::server(data) else {
                    return false;
                };
                // Still out: what was known of it stays.
                if server.unavailable
                    && let Some(known) = self.server_mut(&server.id)
                {
                    known.unavailable = true;
                    return true;
                }
                let states = data["voice_states"]
                    .as_array()
                    .map_or(&[][..], Vec::as_slice);
                tracing::debug!(
                    target: VOICE_PRESENCE,
                    guild = server.id,
                    states = states.len(),
                    "GUILD_CREATE"
                );
                for state in states {
                    self.voice_state(&server.id, state, event);
                }
                for member in data["members"].as_array().into_iter().flatten() {
                    self.learn_member(&server.id, member);
                }
                self.servers.retain(|known| known.id != server.id);
                self.servers.push(Arc::new(server));
                self.sort_servers();
                true
            }
            Event::RelationshipAdd | Event::RelationshipUpdate => {
                self.relationship(data);
                true
            }
            Event::RelationshipRemove => {
                let id = data["id"].as_str().or_else(|| data["user_id"].as_str());
                self.friends.retain(|friend| Some(friend.as_str()) != id);
                self.blocked.retain(|blocked| Some(blocked.as_str()) != id);
                self.ignored.retain(|ignored| Some(ignored.as_str()) != id);
                if let Some(id) = id {
                    self.requests.remove(id);
                    self.nicknames.remove(id);
                    self.friends_since.remove(id);
                }
                true
            }
            Event::GuildMemberUpdate => {
                let Some(guild) = data["guild_id"].as_str() else {
                    return false;
                };
                self.learn_member(guild, data);
                true
            }
            // A server this account left goes with its GUILD_DELETE.
            Event::GuildMemberRemove => {
                let (Some(guild), Some(user)) =
                    (data["guild_id"].as_str(), data["user"]["id"].as_str())
                else {
                    return false;
                };
                self.write_names().forget_member(guild, user);
                false
            }
            Event::GuildRoleCreate | Event::GuildRoleUpdate | Event::GuildRoleDelete => {
                let Some(server) = data["guild_id"]
                    .as_str()
                    .and_then(|guild| self.server_mut(guild))
                else {
                    return false;
                };
                if *event == Event::GuildRoleDelete {
                    if let Some(role) = data["role_id"].as_str() {
                        server.remove_role(role);
                    }
                } else {
                    server.put_role(&data["role"]);
                }
                true
            }
            // The settings of type 1 hold the status.
            Event::UserSettingsProtoUpdate if data["settings"]["type"] == 1 => {
                let Some(encoded) = data["settings"]["proto"].as_str() else {
                    return false;
                };
                self.settings(encoded);
                true
            }
            Event::GuildScheduledEventCreate
            | Event::GuildScheduledEventUpdate
            | Event::GuildScheduledEventDelete => {
                let (Some(server), Some(scheduled)) = (
                    data["guild_id"]
                        .as_str()
                        .and_then(|guild| self.server_mut(guild)),
                    ready::ScheduledEvent::parse(data),
                ) else {
                    return false;
                };
                server.put_event(scheduled, *event == Event::GuildScheduledEventDelete);
                true
            }
            Event::GuildEmojisUpdate => {
                let Some(server) = data["guild_id"]
                    .as_str()
                    .and_then(|guild| self.server_mut(guild))
                else {
                    return false;
                };
                server.emojis = std::sync::Arc::new(ready::emojis(&data["emojis"]));
                true
            }
            // The sticker picker lists the server's own stickers from here.
            Event::GuildStickersUpdate => {
                let Some(server) = data["guild_id"]
                    .as_str()
                    .and_then(|guild| self.server_mut(guild))
                else {
                    return false;
                };
                server.stickers = std::sync::Arc::new(icebreak_discord_proto::stickers::parse_all(
                    &data["stickers"],
                ));
                true
            }
            // Carries the server's own fields, without its channels or members.
            Event::GuildUpdate => {
                let (Some(update), Some(known)) = (
                    ready::server(data),
                    data["id"].as_str().and_then(|id| self.server_mut(id)),
                ) else {
                    return false;
                };
                known.name = update.name;
                known.icon = update.icon;
                known.banner = update.banner;
                // Every GUILD_UPDATE has its owner; a transfer changes it.
                if update.owner_id.is_some() {
                    known.owner_id = update.owner_id;
                }
                known.premium_tier = update.premium_tier;
                known.age_restricted = update.age_restricted;
                known.role_icons_allowed = update.role_icons_allowed;
                known.role_gradients_allowed = update.role_gradients_allowed;
                known.mfa_level = update.mfa_level;
                known.default_level = update.default_level;
                known.forwarding_disabled = update.forwarding_disabled;
                known.verified = update.verified;
                known.community = update.community;
                // Pausing invites or resuming them is a GUILD_UPDATE.
                known.invites_disabled = update.invites_disabled;
                known.invites_paused_until = update.invites_paused_until;
                known.rules_channel = update.rules_channel;
                known.afk_channel = update.afk_channel;
                // A GUILD_UPDATE may leave these out; that isn't zero boosts.
                if !data["premium_subscription_count"].is_null() {
                    known.boosts = update.boosts;
                }
                if !data["premium_progress_bar_enabled"].is_null() {
                    known.boost_bar = update.boost_bar;
                }
                self.sort_servers();
                true
            }
            // This account's Nitro, name and avatar can change while
            // connected, the last two from its profile editor.
            Event::UserUpdate if data["id"].as_str() == Some(self.me.as_str()) => {
                let premium = premium_type(data);
                let shown = |tracker: &Self| {
                    let names = tracker.read_names();
                    (
                        names.user_name(&tracker.me).map(str::to_owned),
                        names.username(&tracker.me).map(str::to_owned),
                        names.avatar(None, &tracker.me),
                        names.decoration(None, &tracker.me),
                        names.nameplate(None, &tracker.me),
                    )
                };
                let before = shown(self);
                self.learn_user(data);
                let mfa = data["mfa_enabled"].as_bool().unwrap_or(self.mfa);
                // Only this account's own USER_UPDATE has `email`, null
                // for none.
                let email = data.get("email").map_or(self.email, Value::is_string);
                let nsfw = data["nsfw_allowed"].as_bool().unwrap_or(self.nsfw_allowed);
                let changed = premium != self.premium
                    || mfa != self.mfa
                    || email != self.email
                    || nsfw != self.nsfw_allowed
                    || shown(self) != before;
                self.premium = premium;
                self.mfa = mfa;
                self.email = email;
                self.nsfw_allowed = nsfw;
                changed
            }
            // An outage, with `unavailable`, keeps the server as last known
            // until its GUILD_CREATE; without, this account left it.
            Event::GuildDelete => {
                let Some(id) = data["id"].as_str() else {
                    return false;
                };
                // Its calls' start times go with its voice states, whether
                // it left or is out: back, it's asked again.
                if let Some(server) = self.servers.iter().find(|server| server.id == id)
                    && server
                        .voice_channels
                        .iter()
                        .any(|channel| self.voice_started.contains_key(&channel.id))
                {
                    let started = Arc::make_mut(&mut self.voice_started);
                    for channel in &server.voice_channels {
                        started.remove(&channel.id);
                    }
                }
                if data["unavailable"].as_bool() == Some(true) {
                    if let Some(server) = self.server_mut(id) {
                        server.unavailable = true;
                    }
                } else {
                    self.servers.retain(|server| server.id != id);
                    self.my_roles.remove(id);
                    self.my_pending.remove(id);
                    self.my_member_flags.remove(id);
                }
                let before = self.voice.len();
                self.voice.retain(|(guild, _), _| guild != id);
                tracing::debug!(
                    target: VOICE_PRESENCE,
                    guild = id,
                    removed = before - self.voice.len(),
                    "GUILD_DELETE"
                );
                true
            }
            Event::ChannelCreate | Event::ChannelUpdate | Event::ChannelDelete
                if data["guild_id"].is_null() =>
            {
                let Some(id) = data["id"].as_str() else {
                    return false;
                };
                match *event {
                    Event::ChannelDelete => {
                        self.private.retain(|private| private.id != id);
                    }
                    Event::ChannelUpdate => self.update_private(data),
                    _ => self.put_private(data),
                }
                true
            }
            Event::ChannelRecipientAdd | Event::ChannelRecipientRemove => {
                let (Some(channel), Some(user)) =
                    (data["channel_id"].as_str(), data["user"]["id"].as_str())
                else {
                    return false;
                };
                self.learn_user(&data["user"]);
                let Some(private) = self
                    .private
                    .iter_mut()
                    .find(|private| private.id == channel)
                else {
                    return false;
                };
                private.recipients.retain(|known| known != user);
                if *event == Event::ChannelRecipientAdd && user != self.me {
                    private.recipients.push(user.to_owned());
                    ready::sort_snowflakes(&mut private.recipients);
                }
                true
            }
            // A DM moves to the top of the list with each new message.
            Event::MessageCreate if data["guild_id"].is_null() => {
                let channel = data["channel_id"].as_str().unwrap_or_default();
                self.private.iter().any(|private| private.id == channel)
            }
            // Friends' presences, and a server's for the people of DMs; the
            // member list takes servers' presences too.
            Event::PresenceUpdate => {
                let user = data["user"]["id"].as_str();
                if !data["guild_id"].is_null() && !user.is_some_and(|user| self.in_private(user)) {
                    if let Some(user) = user {
                        self.platforms(user, data);
                    }
                    return false;
                }
                self.presence(user, data) && self.shows_presence(user)
            }
            // A member list's rows carry presences, which the DMs of those
            // people show too.
            Event::GuildMemberListUpdate => {
                let mut changed = false;
                for op in data["ops"].as_array().into_iter().flatten() {
                    let items = op["items"].as_array().map_or(&[][..], Vec::as_slice);
                    for member in items
                        .iter()
                        .chain([&op["item"]])
                        .map(|item| &item["member"])
                    {
                        let user = member["user"]["id"].as_str();
                        if let (Some(user), true) = (user, member["presence"].is_object()) {
                            self.platforms(user, &member["presence"]);
                        }
                        if member["presence"].is_object()
                            && user.is_some_and(|user| self.in_private(user))
                        {
                            changed |= self.presence(user, &member["presence"])
                                && self.shows_presence(user);
                        }
                    }
                }
                changed
            }
            Event::ChannelCreate | Event::ChannelUpdate | Event::ChannelDelete => {
                let (Some(guild), Some(id)) = (data["guild_id"].as_str(), data["id"].as_str())
                else {
                    return false;
                };
                let Some(server) = self.server_mut(guild) else {
                    return false;
                };
                if *event == Event::ChannelDelete {
                    server.remove_channel(id);
                    self.voice_start(id, None);
                } else {
                    server.put_channel(data);
                }
                true
            }
            Event::VoiceChannelStartTimeUpdate => {
                let Some(id) = data["id"].as_str() else {
                    return false;
                };
                self.voice_start(id, start_time(&data["voice_start_time"]))
            }
            // The answer to op 43, which lists each of the server's voice
            // channels, with a start time only while one is busy.
            // The answer is whole: a voice channel of the server it gives no
            // time has no call going on.
            Event::ChannelInfo => {
                let given: HashMap<&str, u64> = data["channels"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|channel| {
                        Some((
                            channel["id"].as_str()?,
                            start_time(&channel["voice_start_time"])?,
                        ))
                    })
                    .collect();
                let quiet: Vec<String> = data["guild_id"]
                    .as_str()
                    .and_then(|guild| self.servers.iter().find(|server| server.id == guild))
                    .into_iter()
                    .flat_map(|server| &server.voice_channels)
                    .filter(|channel| {
                        !given.contains_key(channel.id.as_str())
                            && self.voice_started.contains_key(&channel.id)
                    })
                    .map(|channel| channel.id.clone())
                    .collect();
                let mut changed = false;
                for channel in quiet {
                    changed |= self.voice_start(&channel, None);
                }
                for (channel, started) in given {
                    changed |= self.voice_start(channel, Some(started));
                }
                changed
            }
            Event::ThreadCreate | Event::ThreadUpdate | Event::ThreadDelete => {
                let (Some(guild), Some(id)) = (data["guild_id"].as_str(), data["id"].as_str())
                else {
                    return false;
                };
                let Some(server) = self.server_mut(guild) else {
                    return false;
                };
                if *event == Event::ThreadDelete {
                    server.remove_channel(id);
                } else {
                    server.put_thread(data);
                }
                true
            }
            Event::ThreadListSync => {
                let Some(server) = data["guild_id"]
                    .as_str()
                    .and_then(|guild| self.server_mut(guild))
                else {
                    return false;
                };
                for thread in data["threads"].as_array().into_iter().flatten() {
                    server.put_thread(thread);
                }
                for member in data["members"].as_array().into_iter().flatten() {
                    if let Some(thread) = member["id"].as_str().and_then(|id| server.thread_mut(id))
                    {
                        thread.join(member);
                    }
                }
                // Each thread's newest message, which its row in a list of
                // threads shows.
                let recent = data["most_recent_messages"].as_array();
                for message in recent.into_iter().flatten() {
                    if let Some(thread) = message["channel_id"]
                        .as_str()
                        .and_then(|id| server.thread_mut(id))
                    {
                        thread.sent(message);
                    }
                }
                let guild = data["guild_id"].as_str();
                let mut names = self
                    .names
                    .write()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                for message in recent.into_iter().flatten() {
                    names.learn_message(guild, message);
                }
                true
            }
            Event::ThreadMemberUpdate => {
                let (Some(guild), Some(id)) = (data["guild_id"].as_str(), data["id"].as_str())
                else {
                    return false;
                };
                let Some(thread) = self
                    .server_mut(guild)
                    .and_then(|server| server.thread_mut(id))
                else {
                    return false;
                };
                thread.join(data);
                true
            }
            // Whether this account joined or left; others' only change
            // the thread's member count, which Icebreak doesn't show.
            Event::ThreadMembersUpdate => {
                let (Some(guild), Some(id)) = (data["guild_id"].as_str(), data["id"].as_str())
                else {
                    return false;
                };
                let me = self.me.clone();
                let added = data["added_members"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|member| member["user_id"] == me.as_str());
                let removed = data["removed_member_ids"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|user| *user == me.as_str());
                let count = data["member_count"]
                    .as_u64()
                    .and_then(|count| u32::try_from(count).ok());
                let preview = ready::member_preview(&data["member_ids_preview"]);
                let known = self
                    .servers
                    .iter()
                    .find(|server| server.id == guild)
                    .and_then(|server| server.threads.iter().find(|thread| thread.id == id))
                    .and_then(|thread| thread.thread.as_deref());
                // Someone else coming or going changes only the count a
                // list of threads shows.
                let recounted = known.is_some_and(|known| {
                    count.is_some_and(|count| count != known.members)
                        || preview
                            .as_ref()
                            .is_some_and(|preview| *preview != known.member_preview)
                });
                if added.is_none() && !removed && !recounted {
                    return false;
                }
                if let Some(member) = added {
                    self.unreads.joined_thread(id, member);
                }
                let Some(thread) = self
                    .server_mut(guild)
                    .and_then(|server| server.thread_mut(id))
                else {
                    return false;
                };
                if let Some(count) = count {
                    thread.members = count;
                }
                if let Some(preview) = preview {
                    thread.member_preview = preview;
                }
                match added {
                    Some(member) => thread.join(member),
                    None if removed => thread.leave(),
                    None => {}
                }
                true
            }
            // A thread counts its messages, which its first message in its
            // channel shows; Discord doesn't send the thread again for it.
            Event::MessageCreate | Event::MessageDelete => {
                let (Some(guild), Some(channel)) =
                    (data["guild_id"].as_str(), data["channel_id"].as_str())
                else {
                    return false;
                };
                let known = self
                    .servers
                    .iter()
                    .find(|server| server.id == guild)
                    .is_some_and(|server| server.threads.iter().any(|thread| thread.id == channel));
                if !known {
                    return false;
                }
                let Some(thread) = self
                    .server_mut(guild)
                    .and_then(|server| server.thread_mut(channel))
                else {
                    return false;
                };
                // Its first message isn't counted: one pointing at the
                // message it was started from, or a forum post's own, which
                // has the post's id.
                let starter = data["type"] == 21;
                let counted = !starter && data["id"].as_str() != Some(channel);
                if *event == Event::MessageCreate {
                    thread.messages += u64::from(counted);
                    if !starter {
                        thread.sent(data);
                    }
                    // A message opens an archived thread again.
                    thread.archived = false;
                } else if counted {
                    thread.messages = thread.messages.saturating_sub(1);
                }
                true
            }
            // Large servers report voice in these until subscribed.
            Event::PassiveUpdateV1 | Event::PassiveUpdateV2 => {
                let Some(guild) = data["guild_id"].as_str() else {
                    return false;
                };
                let members = data["members"]
                    .as_array()
                    .or_else(|| data["updated_members"].as_array());
                for member in members.into_iter().flatten() {
                    self.learn_member(guild, member);
                }
                let states = data["voice_states"]
                    .as_array()
                    .or_else(|| data["updated_voice_states"].as_array())
                    .map_or(&[][..], Vec::as_slice);
                let removed = data["removed_voice_states"]
                    .as_array()
                    .map_or(&[][..], Vec::as_slice);
                // V1 gives everyone in voice there: anyone else left.
                let gone: Vec<String> = if *event == Event::PassiveUpdateV1 {
                    let listed: HashSet<&str> = states
                        .iter()
                        .filter_map(|state| state["user_id"].as_str())
                        .collect();
                    self.voice
                        .keys()
                        .filter(|(server, user)| server == guild && !listed.contains(user.as_str()))
                        .map(|(_, user)| user.clone())
                        .collect()
                } else {
                    Vec::new()
                };
                tracing::debug!(
                    target: VOICE_PRESENCE,
                    guild,
                    updated = states.len(),
                    removed = removed.len() + gone.len(),
                    "{}",
                    event.name()
                );
                for state in states {
                    self.voice_state(guild, state, event);
                }
                let removed = removed.iter().filter_map(Value::as_str);
                for user in gone.iter().map(String::as_str).chain(removed) {
                    self.voice_left(guild, user, event);
                }
                true
            }
            Event::GuildMembersChunk => {
                let Some(guild) = data["guild_id"].as_str() else {
                    return false;
                };
                for member in data["members"].as_array().into_iter().flatten() {
                    self.learn_member(guild, member);
                }
                true
            }
            // Discord sends STREAM_CREATE to the streamer and those who
            // watch, naming the stream's server again when it moves.
            Event::StreamCreate | Event::StreamUpdate | Event::StreamDelete => {
                let Some(key) = data["stream_key"].as_str() else {
                    return false;
                };
                let rtc = data["rtc_server_id"].as_str().map(str::to_owned);
                match (event, rtc) {
                    (Event::StreamDelete, _) => {
                        self.streams.remove(key);
                    }
                    (Event::StreamCreate, Some(rtc)) => {
                        self.streams.insert(key.to_owned(), rtc);
                    }
                    (Event::StreamUpdate, Some(rtc)) => {
                        if let Some(known) = self.streams.get_mut(key) {
                            *known = rtc;
                        }
                    }
                    _ => {}
                }
                false
            }
            _ => false,
        }
    }
}
