use super::*;

impl Tracker {
    /// A fingerprint of all [`Self::conversation`] reads, found as it
    /// finds them, so the names it uses stay remembered.
    pub(super) fn conversation_inputs(
        &self,
        private: &Private,
        marks: Marks,
        names: &Names,
    ) -> u64 {
        let mut hasher = DefaultHasher::new();
        (private, marks).hash(&mut hasher);
        for user in &private.recipients {
            names.user_name(user).hash(&mut hasher);
        }
        if private.group {
            self.group_online(private).hash(&mut hasher);
            if private.icon.is_none()
                && let [first, second, ..] = private.recipients.as_slice()
            {
                for user in [first, second] {
                    names.avatar_hash(user).hash(&mut hasher);
                }
            }
        } else if let Some(user) = private.recipients.first() {
            (
                names.avatar_hash(user),
                self.nicknames.get(user),
                self.presences.get(user),
            )
                .hash(&mut hasher);
            (
                names.server_tag(user),
                names.decoration_sku(None, user),
                names.plate(None, user),
                names.style(None, user),
                names.is_official(user),
            )
                .hash(&mut hasher);
        }
        let call = self.calls.get(&private.id);
        call.is_some().hash(&mut hasher);
        call.and_then(PrivateCall::chosen_region).hash(&mut hasher);
        (self.unreads.last_message(&private.id) == 0).hash(&mut hasher);
        for user in call.into_iter().flat_map(|call| &call.ringing) {
            (user, names.user_name(user), names.avatar_hash(user)).hash(&mut hasher);
        }
        if private.request {
            self.previews.get(&private.id).hash(&mut hasher);
        }
        hasher.finish()
    }

    /// A DM or group DM as the DM list shows it.
    pub(super) fn conversation(
        &self,
        private: &Private,
        marks: Marks,
        names: &Names,
    ) -> Conversation {
        let (muted, unread, mentions, last_read) = marks;
        let name = |user: &String| names.user_name(user).unwrap_or("Discord user");
        // A friend's DM goes by the nickname this account gave them.
        let nickname = |user: &String| self.nicknames.get(user).map(String::as_str);
        let title = match (&private.name, private.recipients.as_slice()) {
            (Some(name), _) => name.clone(),
            (None, []) if private.group => "Unnamed group".into(),
            (None, recipients) if private.group => {
                recipients.iter().map(name).collect::<Vec<_>>().join(", ")
            }
            (None, [user, ..]) => nickname(user).unwrap_or_else(|| name(user)).to_owned(),
            (None, []) => "Discord user".into(),
        };
        let avatar = if private.group {
            private.icon.clone()
        } else {
            private
                .recipients
                .first()
                .map(|user| names.avatar(None, user))
        };
        let group_avatars = if private.group
            && private.icon.is_none()
            && let [first, second, ..] = private.recipients.as_slice()
        {
            Some([first, second].map(|user| GroupMemberAvatar {
                id: user.clone(),
                name: name(user).to_owned(),
                avatar: names.avatar(None, user),
            }))
        } else {
            None
        };
        let call = self.calls.get(&private.id);
        let known = (!private.group)
            .then(|| private.recipients.first())
            .flatten()
            .and_then(|user| self.presences.get(user));
        let ringing = call
            .into_iter()
            .flat_map(|call| &call.ringing)
            .map(|user| VoiceMember {
                joined: None,
                user_id: user.clone(),
                name: name(user).to_owned(),
                avatar: names.avatar(None, user),
                muted: false,
                deafened: false,
                server_muted: false,
                speaking_blocked: false,
                server_deafened: false,
                streaming: false,
                video: false,
                elsewhere: false,
                style: names.style(None, user),
                tag: names.server_tag(user).cloned(),
            })
            .collect();
        let preview = private
            .request
            .then(|| self.previews.get(&private.id).cloned())
            .flatten();
        Conversation {
            id: private.id.clone(),
            name: title,
            named: private.group && private.name.is_some(),
            avatar,
            group_avatars,
            decoration: (!private.group)
                .then(|| private.recipients.first())
                .flatten()
                .and_then(|user| names.decoration(None, user)),
            nameplate: (!private.group)
                .then(|| private.recipients.first())
                .flatten()
                .and_then(|user| names.nameplate(None, user)),
            style: (!private.group)
                .then(|| private.recipients.first())
                .flatten()
                .and_then(|user| names.style(None, user)),
            tag: (!private.group)
                .then(|| private.recipients.first())
                .flatten()
                .and_then(|user| names.server_tag(user).cloned()),
            official: !private.group
                && private
                    .recipients
                    .first()
                    .is_some_and(|user| names.is_official(user)),
            empty: !private.group
                && !private.request
                && self.unreads.last_message(&private.id) == 0,
            group: private.group,
            members: if private.group {
                private.recipients.clone()
            } else {
                Vec::new()
            },
            people: private.recipients.len() + 1,
            owner: private.owner.clone(),
            request: private.request,
            spam: private.spam,
            person: (!private.group)
                .then(|| private.recipients.first().cloned())
                .flatten(),
            unread: unread && !private.spam,
            mentions: if private.request { 0 } else { mentions },
            last_read,
            muted,
            call: call.is_some(),
            call_region: call.and_then(PrivateCall::chosen_region).cloned(),
            ringing,
            presence: if private.group {
                self.group_online(private).then_some(Presence::Online)
            } else {
                known.map(|known| known.presence)
            },
            activity: known.and_then(|known| known.activity.clone()),
            activities: known
                .map(|known| known.activities.clone())
                .unwrap_or_default(),
            preview,
        }
    }

    pub(super) fn learn_member(&mut self, guild: &str, member: &Value) -> bool {
        let names = Arc::clone(&self.names);
        let mut names = names
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        self.learn_member_with(&mut names, guild, member)
    }

    pub(super) fn learn_member_batch(&mut self, guild: &str, members: &[Value]) -> bool {
        if members.is_empty() {
            return false;
        }
        let names = Arc::clone(&self.names);
        let mut names = names
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut changed = false;
        for member in members {
            changed |= self.learn_member_with(&mut names, guild, member);
        }
        changed
    }

    fn learn_member_with(&mut self, names: &mut Names, guild: &str, member: &Value) -> bool {
        let user = member["user_id"]
            .as_str()
            .or_else(|| member["user"]["id"].as_str());
        let before = names.version();
        names.learn_member(guild, member);
        let names_changed = names.version() != before;
        let in_voice = user.is_some_and(|user| {
            self.voice
                .get(guild)
                .is_some_and(|members| members.contains_key(user))
                || self.heard.as_ref().is_some_and(|heard| {
                    heard.guild == guild && heard.users.iter().any(|u| u == user)
                })
        });
        if in_voice {
            // A newly learned user may not bump Names::version().
            self.voice_cache = None;
        }
        let mut own_changed = false;
        if user == Some(self.me.as_str()) {
            let unreads_gen = self.unreads.guild_generation(guild);
            self.unreads.learn_own_member(guild, member);
            own_changed |= self.unreads.guild_generation(guild) != unreads_gen;
            if let Some(pending) = member["pending"].as_bool()
                && self.my_pending.get(guild).copied() != Some(pending)
            {
                self.my_pending.insert(guild.to_owned(), pending);
                own_changed = true;
            }
            if let Some(flags) = member["flags"].as_u64()
                && self.my_member_flags.get(guild).copied() != Some(flags)
            {
                self.my_member_flags.insert(guild.to_owned(), flags);
                own_changed = true;
            }
            if let Some(roles) = member["roles"].as_array() {
                let same = self.my_roles.get(guild).is_some_and(|held| {
                    let mut iter = roles.iter().filter_map(Value::as_str);
                    held.iter().all(|old| iter.next() == Some(old.as_str()))
                        && iter.next().is_none()
                });
                if !same {
                    let roles = roles
                        .iter()
                        .filter_map(|role| role.as_str().map(str::to_owned))
                        .collect();
                    self.my_roles.insert(guild.to_owned(), roles);
                    own_changed = true;
                }
            }
        }
        let visible_user = in_voice
            || user.is_some_and(|user| {
                user == self.me.as_str()
                    || self.private_users.contains(user)
                    || self.friend_set.contains(user)
            });
        own_changed || (names_changed && visible_user)
    }

    /// `merged_members` lists members per guild, in the same order as `guilds`.
    pub(super) fn learn_members(&mut self, guilds: &Value, merged: &Value) {
        let names = Arc::clone(&self.names);
        let mut names = names
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let guilds = guilds.as_array().into_iter().flatten();
        let merged = merged.as_array().into_iter().flatten();
        for (guild, members) in guilds.zip(merged) {
            let Some(guild) = guild["id"].as_str() else {
                continue;
            };
            for member in members.as_array().into_iter().flatten() {
                self.learn_member_with(&mut names, guild, member);
            }
        }
    }

    pub(super) fn read_names(&self) -> std::sync::RwLockReadGuard<'_, Names> {
        self.names
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(super) fn write_names(&self) -> std::sync::RwLockWriteGuard<'_, Names> {
        self.names
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// When the next thread this account is in goes quiet after `now`, or
    /// its next timeout ends, in Unix milliseconds: a snapshot then stops
    /// listing the thread under its channel, or gives back what the
    /// timeout took.
    pub(in super::super) fn next_quiet(&self, now: u64) -> Option<u64> {
        let names = self.read_names();
        let timeouts = self
            .servers
            .iter()
            .filter_map(|server| names.timed_out_until(&server.id, &self.me));
        self.servers
            .iter()
            .flat_map(|server| server.threads.iter())
            .filter_map(|thread| {
                let details = thread.thread.as_deref()?;
                let at = details.quiet_at(&thread.id);
                (details.joined && !details.archived && at != u64::MAX).then_some(at)
            })
            .chain(timeouts)
            .filter(|at| *at > now)
            .min()
    }

    /// The account as it is now, but for [`Snapshot::listed`], which the
    /// member lists know.
    pub(in super::super) fn snapshot(&mut self) -> Snapshot {
        let now = now_ms();
        let names = self
            .names
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let names_version = names.version();
        static EMPTY_VOICE: std::sync::LazyLock<VoiceStates> =
            std::sync::LazyLock::new(VoiceStates::default);
        let voice = if self.voice.is_empty() && self.heard.is_none() {
            EMPTY_VOICE.clone()
        } else if let Some((v_gen, n_ver, cached)) = &self.voice_cache
            && *v_gen == self.voice_gen
            && *n_ver == names_version
        {
            cached.clone()
        } else {
            let mut voice: HashMap<String, Vec<VoiceMember>> = HashMap::new();
            let mut all_known = true;
            for (guild, members) in &self.voice {
                let guild_ref = server(guild);
                for (user, entry) in members {
                    let display = names.name(guild, user);
                    all_known &= display.is_some() && names.user_name(user).is_some();
                    voice
                        .entry(entry.channel.clone())
                        .or_default()
                        .push(VoiceMember {
                            user_id: user.clone(),
                            name: display.unwrap_or("Discord user").to_owned(),
                            avatar: names.avatar(guild_ref, user),
                            muted: entry.muted || entry.server_muted,
                            deafened: entry.deafened || entry.server_deafened,
                            server_muted: entry.server_muted,
                            speaking_blocked: entry.speaking_blocked,
                            server_deafened: entry.server_deafened,
                            streaming: entry.streaming,
                            video: entry.video,
                            elsewhere: *user == self.me && self.elsewhere(entry),
                            joined: entry.joined,
                            style: names.style(guild_ref, user),
                            tag: names.server_tag(user).cloned(),
                        });
                }
            }
            // Those connected to this account's call whom the gateway's voice
            // states miss; once it reports them, its state stands.
            if let Some(heard) = &self.heard {
                let guild_voice = self.voice.get(&heard.guild);
                let guild_ref = server(&heard.guild);
                for user in &heard.users {
                    if guild_voice.is_some_and(|members| members.contains_key(user)) {
                        continue;
                    }
                    let display = names.name(&heard.guild, user);
                    all_known &= display.is_some() && names.user_name(user).is_some();
                    voice
                        .entry(heard.channel.clone())
                        .or_default()
                        .push(VoiceMember {
                            joined: None,
                            user_id: user.clone(),
                            name: display.unwrap_or("Discord user").to_owned(),
                            avatar: names.avatar(guild_ref, user),
                            muted: false,
                            deafened: false,
                            server_muted: false,
                            speaking_blocked: false,
                            server_deafened: false,
                            streaming: false,
                            video: false,
                            elsewhere: false,
                            style: names.style(guild_ref, user),
                            tag: names.server_tag(user).cloned(),
                        });
                }
            }
            for members in voice.values_mut() {
                members.sort_by(|a, b| {
                    cmp_ignore_case(&a.name, &b.name).then_with(|| a.user_id.cmp(&b.user_id))
                });
            }
            let voice = VoiceStates::new(voice);
            self.voice_cache = all_known.then(|| (self.voice_gen, names_version, voice.clone()));
            voice
        };
        // Mark what this account may do in each channel, reusing the servers
        // and marks the last snapshot published the same. Each moves from
        // the last snapshot's map to this one's with its id.
        let mut published = std::mem::take(&mut self.emptied);
        published.reserve(self.servers.len());
        let mut servers = Vec::with_capacity(self.servers.len());
        for server in &self.servers {
            let unreads_gen = self.unreads.guild_generation(&server.id);
            let roles = self.my_roles.get(&server.id).map_or(&[][..], Vec::as_slice);
            let owner = server.owner_id.as_deref() == Some(self.me.as_str());
            let member_flags = self.my_member_flags.get(&server.id).copied();
            let bypass = member_flags.is_some_and(|flags| {
                flags & icebreak_discord_proto::onboarding::BYPASSES_VERIFICATION != 0
            });
            let pending =
                !owner && !bypass && self.my_pending.get(&server.id).copied().unwrap_or(false);
            // Discord's client takes a member back to onboarding only once
            // it started (`STARTED_ONBOARDING`) and didn't finish: one who
            // joined before the server turned onboarding on has neither.
            let onboarding_needed = !owner
                && server.onboarding
                && member_flags.is_some_and(|flags| {
                    flags & icebreak_discord_proto::onboarding::STARTED_ONBOARDING != 0
                        && flags & icebreak_discord_proto::onboarding::COMPLETED_ONBOARDING == 0
                });
            let timeout = names
                .timed_out_until(&server.id, &self.me)
                .filter(|until| *until > now);
            let (id, last) = match self.published.remove_entry(&server.id) {
                Some((id, last)) => (id, Some(last)),
                None => (server.id.clone(), None),
            };
            let last = last.filter(|last| {
                Arc::ptr_eq(&last.source, server)
                    && last.listed.marks.roles == roles
                    && last.listed.marks.pending == pending
                    && last.listed.marks.onboarding_needed == onboarding_needed
                    && last.timeout == timeout
            });
            // What the account may do stays while the server, its roles,
            // onboarding/verification state, and its timeout do; marks stay
            // while unreads haven't changed and no mute/quiet timer expired.
            let (listed, next_change) = match last {
                Some(last) if last.unreads_gen == unreads_gen && now < last.next_change => {
                    (last.listed, last.next_change)
                }
                Some(last) => {
                    let MarkedServer { server, marks } = last.listed;
                    let marks = match marks.unread(&server, &self.unreads, now) {
                        Some(marks) => Arc::new(marks),
                        None => marks,
                    };
                    let next_change = next_server_change(&server, &self.unreads, now);
                    (MarkedServer { server, marks }, next_change)
                }
                None => {
                    let server = match timeout {
                        Some(until) => Arc::new(Server {
                            my_timeout: Some(ready::Timeout {
                                user: self.me.clone(),
                                until,
                            }),
                            ..(**server).clone()
                        }),
                        None => server.clone(),
                    };
                    let marks = ServerMarks::new(
                        &server,
                        &self.me,
                        roles,
                        pending,
                        onboarding_needed,
                        &self.unreads,
                        now,
                    );
                    let next_change = next_server_change(&server, &self.unreads, now);
                    (
                        MarkedServer {
                            server,
                            marks: Arc::new(marks),
                        },
                        next_change,
                    )
                }
            };
            servers.push(listed.clone());
            published.insert(
                id,
                Published {
                    source: server.clone(),
                    timeout,
                    unreads_gen,
                    next_change,
                    listed,
                },
            );
        }
        // What's left is of servers this account left.
        self.published.clear();
        self.emptied = std::mem::replace(&mut self.published, published);
        let mut kept = std::mem::take(&mut self.kept);
        let people = self.people(&names, &mut kept, now);
        self.kept = kept;
        Snapshot {
            status: Status::Online,
            user_id: Some(self.me.clone()),
            account: names.user_name(&self.me).map(|name| Account {
                name: name.to_owned(),
                username: names.username(&self.me).unwrap_or_default().to_owned(),
                avatar: names.avatar(None, &self.me),
                decoration: names.decoration(None, &self.me),
                nameplate: names.nameplate(None, &self.me),
                premium_type: self.premium,
                mfa_enabled: self.mfa,
                has_email: self.email,
                nsfw_allowed: self.nsfw_allowed,
                nsfw_commands_in_dms: self.nsfw_commands_in_dms,
            }),
            servers,
            folders: self.folders.clone(),
            favorites: self.favorites.clone(),
            conversations: people.conversations,
            friends: people.friends,
            friend_list: people.friend_list,
            blocked: people.blocked,
            blocked_list: people.blocked_list,
            ignored: people.ignored,
            ignored_list: people.ignored_list,
            presence: self.status.clone(),
            custom_status: self
                .custom_status
                .clone()
                .filter(|custom| !custom.expired(now)),
            show_game: self.show_game,
            connections_changed: self.connections_changed,
            status_settings: self.status_settings.clone(),
            privacy: self.privacy.clone(),
            soundboard_volume: self.soundboard_volume,
            join_sounds: self.join_sounds.clone(),
            playing: self.playing.clone(),
            own_activities: self.own_activities.clone(),
            friend_requests: people.friend_requests,
            voice,
            voice_started: self.voice_started.clone(),
            listed: None,
            viewing: self.viewing.iter().chain(&self.beside).cloned().collect(),
            names: super::super::SharedNames::new(self.names.clone()),
        }
    }
}

/// Soonest timestamp after `now` (Unix ms) when any mute or thread quiet
/// state on `server` changes by itself.
fn next_server_change(server: &Server, unreads: &Unreads, now: u64) -> u64 {
    let mut next = unreads
        .settings(&server.id)
        .and_then(|settings| settings.next_end(now))
        .unwrap_or(u64::MAX);
    for thread in server.threads.iter() {
        if let Some(details) = thread.thread.as_deref() {
            let quiet = details.quiet_at(&thread.id);
            if quiet > now && quiet < next {
                next = quiet;
            }
            if details.mute.muted
                && let Some(until) = details.mute.until
                && until > now
                && until < next
            {
                next = until;
            }
        }
    }
    next
}
