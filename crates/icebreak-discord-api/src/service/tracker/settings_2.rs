use super::*;

impl Tracker {
    /// Learns the status from settings, all or some of them, in base64.
    pub(super) fn settings(&mut self, encoded: &str) {
        // Each change to the status settings starts from these, whole.
        if let Some(status) = settings::status_field(encoded) {
            self.status_settings = Some(status.into());
        }
        if let Some(privacy) = settings::read_privacy(encoded)
            && *self.privacy != privacy
        {
            self.privacy = Arc::new(privacy);
        }
        let read = settings::read(encoded);
        if let Some(status) = read.status.filter(|status| !status.is_empty()) {
            self.status = status;
        }
        if let Some(custom) = read.custom {
            self.custom_status = custom;
        }
        if let Some(timeout) = read.afk_timeout {
            self.afk_timeout = timeout;
        }
        if let Some(shown) = read.show_game {
            self.show_game = shown;
        }
        if let Some(offered) = read.nsfw_commands_in_dms {
            self.nsfw_commands_in_dms = offered;
        }
        self.favorite_settings(encoded);
        let soundboard = icebreak_discord_proto::soundboard::read_settings(encoded);
        if let Some(volume) = soundboard.volume {
            self.soundboard_volume = Some(volume);
        }
        if let Some(join_sounds) = soundboard.join_sounds {
            self.join_sounds = join_sounds.into();
        }
        if let Some(list) = settings::server_list(encoded)
            && *self.server_list != list
        {
            self.set_server_list(Arc::new(list));
        }
    }

    pub(in super::super) fn favorite_settings(&mut self, encoded: &str) {
        if let Ok(Some(favorites)) = icebreak_discord_proto::favorites::read(encoded)
            && *self.favorites != favorites
        {
            self.favorites = Arc::new(favorites);
        }
    }

    pub(in super::super) fn file_server(
        &mut self,
        server: &str,
        source_folder: bool,
        target: &str,
        folder: bool,
        before: Option<bool>,
    ) -> Option<super::super::ServerListWrite> {
        let joined = self.servers.iter().map(|server| server.id.as_str());
        let patch = settings::file_server(
            &self.server_list,
            joined,
            server,
            source_folder,
            target,
            folder,
            before,
        )?;
        self.show_server_list(patch)
    }

    pub(in super::super) fn edit_folder(
        &mut self,
        folder: &str,
        name: Option<&str>,
        color: Option<u32>,
    ) -> Option<super::super::ServerListWrite> {
        let joined = self.servers.iter().map(|server| server.id.as_str());
        let patch = settings::edit_folder(&self.server_list, joined, folder, name, color)?;
        self.show_server_list(patch)
    }

    /// Shows the server list `patch` writes before Discord has it; none when
    /// it's the one that shows.
    fn show_server_list(&mut self, patch: String) -> Option<super::super::ServerListWrite> {
        let shown = settings::server_list(&patch)?;
        if *self.server_list == shown {
            return None;
        }
        let shown = Arc::new(shown);
        let previous = self.server_list.clone();
        self.set_server_list(shown.clone());
        Some(super::super::ServerListWrite {
            patch,
            previous,
            shown,
        })
    }

    pub(in super::super) fn restore_server_list(
        &mut self,
        change: super::super::ServerListWrite,
    ) -> bool {
        if !Arc::ptr_eq(&self.server_list, &change.shown) {
            return false;
        }
        self.set_server_list(change.previous);
        true
    }

    pub(super) fn set_server_list(&mut self, list: Arc<settings::ServerList>) {
        self.folders = Arc::from(list.folders.as_slice());
        self.server_list = list;
        self.sort_servers();
    }

    /// A server to change, copied first if a snapshot shares it.
    pub(super) fn server_mut(&mut self, id: &str) -> Option<&mut Server> {
        self.servers
            .iter_mut()
            .find(|server| server.id == id)
            .map(Arc::make_mut)
    }

    /// Orders the servers as the account's server list does. Those its
    /// settings don't list yet go first, the latest joined first, as Discord
    /// shows a server just joined.
    pub(super) fn sort_servers(&mut self) {
        let place: HashMap<&str, usize> = self
            .server_list
            .order
            .iter()
            .enumerate()
            .map(|(index, id)| (id.as_str(), index))
            .collect();
        self.servers.sort_by(|a, b| {
            match (place.get(a.id.as_str()), place.get(b.id.as_str())) {
                (Some(a), Some(b)) => a.cmp(b),
                (Some(_), None) => std::cmp::Ordering::Greater,
                (None, Some(_)) => std::cmp::Ordering::Less,
                (None, None) => b.joined_at.cmp(&a.joined_at),
            }
            .then_with(|| cmp_ignore_case(&a.name, &b.name))
            .then_with(|| a.id.cmp(&b.id))
        });
    }

    /// Takes in the channel on screen; returns whether what lists changed,
    /// which it does when a thread comes or goes.
    pub(in super::super) fn view(&mut self, guild: &str, channel: Option<&str>) -> bool {
        let changed = self.is_thread(self.viewing.as_deref()) || self.is_thread(channel);
        self.viewing = channel.filter(|_| guild != PRIVATE).map(str::to_owned);
        changed
    }

    /// Takes in the thread shown beside the channel on screen, or that
    /// none is; returns whether what lists changed.
    pub(in super::super) fn beside(&mut self, thread: Option<&str>) -> bool {
        let changed = self.beside.as_deref() != thread;
        self.beside = thread.map(str::to_owned);
        changed
    }

    pub(super) fn is_thread(&self, id: Option<&str>) -> bool {
        id.is_some_and(|id| {
            self.servers
                .iter()
                .any(|server| server.threads.iter().any(|thread| thread.id == id))
        })
    }

    /// The channel whose member list shows for a channel: a thread's
    /// channel, as Discord sends no list for a thread.
    pub(in super::super) fn listed_channel(&self, guild: &str, channel: String) -> String {
        let parent = self
            .servers
            .iter()
            .find(|server| server.id == guild)
            .and_then(|server| {
                let known = server.channel(&channel)?;
                known.thread.as_ref()?;
                known.parent.clone()
            });
        parent.unwrap_or(channel)
    }

    /// Who can read a server's channel; see [`ready::Server::readers`].
    pub(in super::super) fn readers(&self, guild: &str, channel: &str) -> String {
        self.servers
            .iter()
            .find(|server| server.id == guild)
            .map_or_else(
                || format!("channel:{channel}"),
                |server| server.readers(channel),
            )
    }

    /// The presence this session shows, as the settings say, and `away`.
    pub(in super::super) fn own_presence(&self, away: settings::Away) -> Value {
        settings::presence(&self.status, self.custom_status.as_ref(), now_ms(), away)
    }

    /// Learns a relationship object: a friend, or someone who no longer is one.
    pub(super) fn relationship(&mut self, relationship: &Value) {
        if relationship["user"].is_object() {
            self.learn_user(&relationship["user"]);
        }
        let Some(id) = relationship["id"]
            .as_str()
            .or_else(|| relationship["user_id"].as_str())
        else {
            return;
        };
        // An update may leave out what hasn't changed.
        if let Some(ignored) = relationship["user_ignored"].as_bool() {
            self.ignored.retain(|user| user != id);
            if ignored {
                self.ignored.push(id.to_owned());
            }
        }
        if relationship.get("nickname").is_some() {
            match relationship["nickname"]
                .as_str()
                .filter(|nickname| !nickname.is_empty())
            {
                Some(nickname) => self.nicknames.insert(id.to_owned(), nickname.to_owned()),
                None => self.nicknames.remove(id),
            };
        }
        // When a friendship began, kept for friends alone: a request keeps
        // its own `since`, and a block needs none.
        let since = relationship["since"]
            .as_str()
            .and_then(icebreak_discord_proto::message::iso_ms);
        let Some(kind) = relationship["type"].as_u64() else {
            if let Some(since) = since
                && self.friend_set.contains(id)
            {
                self.friends_since.insert(id.to_owned(), since);
            }
            return;
        };
        self.friends.retain(|friend| friend != id);
        self.friend_set.remove(id);
        self.blocked.retain(|blocked| blocked != id);
        self.requests.remove(id);
        if kind != FRIEND {
            self.friends_since.remove(id);
        }
        match kind {
            FRIEND => {
                self.friends.push(id.to_owned());
                self.friend_set.insert(id.to_owned());
                if let Some(since) = since {
                    self.friends_since.insert(id.to_owned(), since);
                }
            }
            BLOCKED => self.blocked.push(id.to_owned()),
            INCOMING_REQUEST | OUTGOING_REQUEST => {
                let spam = relationship["is_spam_request"].as_bool().unwrap_or(false);
                let since = relationship["since"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned();
                self.requests
                    .insert(id.to_owned(), (kind == INCOMING_REQUEST, spam, since));
            }
            _ => {}
        }
    }

    /// The lists of people a snapshot gives: those that stayed the same
    /// since the last are shared with it.
    pub(super) fn people(&self, names: &Names, kept: &mut Kept, now: u64) -> People {
        let friends = shared(&mut kept.friends, fingerprint(&self.friends), || {
            self.friends.as_slice().into()
        });
        let blocked = shared(&mut kept.blocked, fingerprint(&self.blocked), || {
            self.blocked.as_slice().into()
        });
        let ignored = shared(&mut kept.ignored, fingerprint(&self.ignored), || {
            self.ignored.as_slice().into()
        });
        // What each list shows of a person, found as building it would, so
        // the names it uses stay remembered.
        let shown = |hasher: &mut DefaultHasher, user: &String| {
            (user, names.user_name(user), names.avatar_hash(user)).hash(hasher);
        };
        let mut hasher = DefaultHasher::new();
        for user in &self.friends {
            shown(&mut hasher, user);
            (
                self.nicknames.get(user),
                self.friends_since.get(user),
                self.presences.get(user),
            )
                .hash(&mut hasher);
        }
        let friend_list = shared(&mut kept.friend_list, hasher.finish(), || {
            self.friend_list(names).into()
        });
        let mut hasher = DefaultHasher::new();
        for user in &self.blocked {
            shown(&mut hasher, user);
            names.username(user).hash(&mut hasher);
        }
        let blocked_list = shared(&mut kept.blocked_list, hasher.finish(), || {
            Self::user_list(&self.blocked, names).into()
        });
        let mut hasher = DefaultHasher::new();
        for user in &self.ignored {
            shown(&mut hasher, user);
            names.username(user).hash(&mut hasher);
        }
        let ignored_list = shared(&mut kept.ignored_list, hasher.finish(), || {
            Self::user_list(&self.ignored, names).into()
        });
        let mut hasher = DefaultHasher::new();
        for (user, request) in &self.requests {
            shown(&mut hasher, user);
            request.hash(&mut hasher);
        }
        let friend_requests = shared(&mut kept.friend_requests, hasher.finish(), || {
            self.friend_requests(names).into()
        });
        People {
            conversations: self.conversations(names, &mut kept.conversations, now),
            friends,
            friend_list,
            blocked,
            blocked_list,
            ignored,
            ignored_list,
            friend_requests,
        }
    }

    /// Friend requests waiting for an answer, incoming then outgoing, the
    /// newest first.
    pub(super) fn friend_requests(&self, names: &Names) -> Vec<FriendRequest> {
        let mut requests: Vec<_> = self.requests.iter().collect();
        requests.sort_by(|(_, a), (_, b)| b.0.cmp(&a.0).then_with(|| b.2.cmp(&a.2)));
        requests
            .into_iter()
            .map(|(user, (incoming, spam, _))| FriendRequest {
                user_id: user.clone(),
                name: names.user_name(user).unwrap_or("Discord user").to_owned(),
                avatar: names.avatar(None, user),
                incoming: *incoming,
                spam: *spam,
            })
            .collect()
    }

    /// The friends by name, with what Discord says of each.
    pub(super) fn friend_list(&self, names: &Names) -> Vec<Friend> {
        let mut friends: Vec<Friend> = self
            .friends
            .iter()
            .map(|user| {
                let known = self.presences.get(user);
                let nickname = self.nicknames.get(user).cloned();
                Friend {
                    tag: names.server_tag(user).cloned(),
                    user_id: user.clone(),
                    name: nickname.clone().unwrap_or_else(|| {
                        names.user_name(user).unwrap_or("Discord user").to_owned()
                    }),
                    nickname,
                    since: self.friends_since.get(user).copied(),
                    avatar: names.avatar(None, user),
                    decoration: names.decoration(None, user),
                    presence: known.map(|known| known.presence),
                    activity: known.and_then(|known| known.activity.clone()),
                    activities: known
                        .map(|known| known.activities.clone())
                        .unwrap_or_default(),
                    style: names.style(None, user),
                }
            })
            .collect();
        friends.sort_by(|a, b| {
            cmp_ignore_case(&a.name, &b.name).then_with(|| a.user_id.cmp(&b.user_id))
        });
        friends
    }

    /// People (blocked or ignored) sorted by display name.
    pub(super) fn user_list(ids: &[String], names: &Names) -> Vec<BlockedUser> {
        let mut list: Vec<BlockedUser> = ids
            .iter()
            .map(|user| {
                let name = names.user_name(user).unwrap_or("Discord user");
                BlockedUser {
                    user_id: user.clone(),
                    name: name.to_owned(),
                    // Under their name only when it's a display name.
                    username: names
                        .username(user)
                        .filter(|username| *username != name)
                        .map(str::to_owned),
                    avatar: names.avatar(None, user),
                }
            })
            .collect();
        list.sort_by(|a, b| {
            cmp_ignore_case(&a.name, &b.name).then_with(|| a.user_id.cmp(&b.user_id))
        });
        list
    }

    /// DMs and group DMs, the latest conversation first. Each one the
    /// last snapshot gave the same is shared with it.
    pub(super) fn conversations(
        &self,
        names: &Names,
        kept: &mut HashMap<String, (u64, Arc<Conversation>)>,
        now: u64,
    ) -> Vec<Arc<Conversation>> {
        let mut private: Vec<&Private> = self.private.iter().collect();
        // Discord orders by the newest message, or when the DM opened.
        private.sort_by_cached_key(|private| {
            let opened = private.id.parse().unwrap_or_default();
            std::cmp::Reverse(self.unreads.last_message(&private.id).max(opened))
        });
        let conversations: Vec<_> = private
            .into_iter()
            .map(|private| {
                let marks = self.unreads.private_marks_at(&private.id, now);
                let inputs = self.conversation_inputs(private, marks, names);
                let made = || Arc::new(self.conversation(private, marks, names));
                match kept.get_mut(private.id.as_str()) {
                    Some((last, conversation)) if *last == inputs => conversation.clone(),
                    Some(slot) => {
                        *slot = (inputs, made());
                        slot.1.clone()
                    }
                    None => {
                        let conversation = made();
                        kept.insert(private.id.clone(), (inputs, conversation.clone()));
                        conversation
                    }
                }
            })
            .collect();
        // Each DM closed leaves one more kept than listed.
        if kept.len() > conversations.len() {
            let open: HashSet<&str> = self.private.iter().map(|private| &*private.id).collect();
            kept.retain(|id, _| open.contains(id.as_str()));
        }
        conversations
    }

    /// Whether any other member of a group DM is actively online (desktop,
    /// web, or mobile).
    pub(super) fn group_online(&self, private: &Private) -> bool {
        private.group
            && private.recipients.iter().any(|user| {
                self.presences.get(user).is_some_and(|known| {
                    matches!(known.presence, Presence::Online | Presence::Mobile)
                })
            })
    }
}
