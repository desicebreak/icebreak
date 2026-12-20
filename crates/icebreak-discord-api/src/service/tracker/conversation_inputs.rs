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

    pub(super) fn learn_member(&mut self, guild: &str, member: &Value) {
        self.write_names().learn_member(guild, member);
        let user = member["user_id"]
            .as_str()
            .or_else(|| member["user"]["id"].as_str());
        if user == Some(self.me.as_str()) {
            self.unreads.learn_own_member(guild, member);
            if let Some(pending) = member["pending"].as_bool() {
                self.my_pending.insert(guild.to_owned(), pending);
            }
            if let Some(flags) = member["flags"].as_u64() {
                self.my_member_flags.insert(guild.to_owned(), flags);
            }
        }
        if user == Some(self.me.as_str())
            && let Some(roles) = member["roles"].as_array()
        {
            let roles = roles
                .iter()
                .filter_map(|role| role.as_str().map(str::to_owned))
                .collect();
            self.my_roles.insert(guild.to_owned(), roles);
        }
    }

    /// `merged_members` lists members per guild, in the same order as `guilds`.
    pub(super) fn learn_members(&mut self, guilds: &Value, merged: &Value) {
        let guilds = guilds.as_array().into_iter().flatten();
        let merged = merged.as_array().into_iter().flatten();
        for (guild, members) in guilds.zip(merged) {
            let Some(guild) = guild["id"].as_str() else {
                continue;
            };
            for member in members.as_array().into_iter().flatten() {
                self.learn_member(guild, member);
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
        let names = self
            .names
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut voice: HashMap<String, Vec<VoiceMember>> = HashMap::new();
        for ((guild, user), entry) in &self.voice {
            voice
                .entry(entry.channel.clone())
                .or_default()
                .push(VoiceMember {
                    user_id: user.clone(),
                    name: names.name(guild, user).unwrap_or("Discord user").to_owned(),
                    avatar: names.avatar(server(guild), user),
                    muted: entry.muted || entry.server_muted,
                    deafened: entry.deafened || entry.server_deafened,
                    server_muted: entry.server_muted,
                    speaking_blocked: entry.speaking_blocked,
                    server_deafened: entry.server_deafened,
                    streaming: entry.streaming,
                    video: entry.video,
                    elsewhere: *user == self.me && self.elsewhere(entry),
                    joined: entry.joined,
                    style: names.style(server(guild), user),
                    tag: names.server_tag(user).cloned(),
                });
        }
        // Those connected to this account's call whom the gateway's voice
        // states miss; once it reports them, its state stands.
        if let Some(heard) = &self.heard {
            let mut key = (heard.guild.clone(), String::new());
            for user in &heard.users {
                key.1.clear();
                key.1.push_str(user);
                if self.voice.contains_key(&key) {
                    continue;
                }
                voice
                    .entry(heard.channel.clone())
                    .or_default()
                    .push(VoiceMember {
                        joined: None,
                        user_id: user.clone(),
                        name: names
                            .name(&heard.guild, user)
                            .unwrap_or("Discord user")
                            .to_owned(),
                        avatar: names.avatar(server(&heard.guild), user),
                        muted: false,
                        deafened: false,
                        server_muted: false,
                        speaking_blocked: false,
                        server_deafened: false,
                        streaming: false,
                        video: false,
                        elsewhere: false,
                        style: names.style(server(&heard.guild), user),
                        tag: names.server_tag(user).cloned(),
                    });
            }
        }
        for members in voice.values_mut() {
            members.sort_by(|a, b| {
                a.name
                    .to_lowercase()
                    .cmp(&b.name.to_lowercase())
                    .then_with(|| a.user_id.cmp(&b.user_id))
            });
        }
        // Mark what this account may do in each channel, reusing the servers
        // and marks the last snapshot published the same. Each moves from
        // the last snapshot's map to this one's with its id.
        let mut published = std::mem::take(&mut self.emptied);
        published.reserve(self.servers.len());
        let mut servers = Vec::with_capacity(self.servers.len());
        let now = now_ms();
        for server in &self.servers {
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
            // onboarding/verification state, and its timeout do.
            let listed = match last {
                Some(last) => {
                    let MarkedServer { server, marks } = last.listed;
                    match marks.unread(&server, &self.unreads, now) {
                        Some(marks) => MarkedServer {
                            server,
                            marks: Arc::new(marks),
                        },
                        None => MarkedServer { server, marks },
                    }
                }
                None => {
                    // A timeout in force takes what the account may do
                    // away; a copy of the server carries it while it lasts.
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
                    MarkedServer {
                        server,
                        marks: Arc::new(marks),
                    }
                }
            };
            servers.push(listed.clone());
            published.insert(
                id,
                Published {
                    source: server.clone(),
                    timeout,
                    listed,
                },
            );
        }
        // What's left is of servers this account left.
        self.published.clear();
        self.emptied = std::mem::replace(&mut self.published, published);
        let mut kept = std::mem::take(&mut self.kept);
        let people = self.people(&names, &mut kept);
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
            folders: self.server_list.folders.clone(),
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
                .filter(|custom| !custom.expired(now_ms())),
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
