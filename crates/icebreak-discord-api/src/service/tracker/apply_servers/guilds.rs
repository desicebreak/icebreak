use super::*;

impl Tracker {
    pub(super) fn apply_guilds(&mut self, event: &Event, data: &Value) -> bool {
        match event {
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
                if let Some(members) = data["members"].as_array() {
                    self.learn_member_batch(&server.id, members);
                }
                self.unreads.register_server(&server);
                self.servers.retain(|known| known.id != server.id);
                self.servers.push(Arc::new(server));
                self.sort_servers();
                true
            }
            Event::GuildMemberUpdate => {
                let Some(guild) = data["guild_id"].as_str() else {
                    return false;
                };
                self.learn_member(guild, data)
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
                known.onboarding = update.onboarding;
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
                let removed = self.voice.remove(id).map_or(0, |members| members.len());
                if removed > 0 {
                    self.voice_gen = self.voice_gen.wrapping_add(1);
                }
                tracing::debug!(
                    target: VOICE_PRESENCE,
                    guild = id,
                    removed,
                    "GUILD_DELETE"
                );
                true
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
                            if self.in_private(user) {
                                changed |= self.presence_known(user, &member["presence"]);
                            }
                        }
                    }
                }
                changed
            }
            // Large servers report voice in these until subscribed.
            Event::PassiveUpdateV1 | Event::PassiveUpdateV2 => {
                let Some(guild) = data["guild_id"].as_str() else {
                    return false;
                };
                let mut changed = false;
                let members = data["members"]
                    .as_array()
                    .or_else(|| data["updated_members"].as_array());
                if let Some(members) = members {
                    changed |= self.learn_member_batch(guild, members);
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
                        .get(guild)
                        .into_iter()
                        .flat_map(HashMap::keys)
                        .filter(|user| !listed.contains(user.as_str()))
                        .cloned()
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
                    changed |= self.voice_state(guild, state, event);
                }
                let removed = removed.iter().filter_map(Value::as_str);
                for user in gone.iter().map(String::as_str).chain(removed) {
                    changed |= self.voice_left(guild, user, event);
                }
                changed
            }
            Event::GuildMembersChunk => {
                let Some(guild) = data["guild_id"].as_str() else {
                    return false;
                };
                data["members"]
                    .as_array()
                    .is_some_and(|members| self.learn_member_batch(guild, members))
            }
            _ => false,
        }
    }
}
