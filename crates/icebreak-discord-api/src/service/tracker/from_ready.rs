use super::*;

impl Tracker {
    #[cfg(test)]
    pub(in super::super) fn from_ready(
        me: String,
        ready: &Value,
        names: Arc<RwLock<Names>>,
    ) -> Self {
        Self::from_ready_with_cache(me, ready, names, &[], None)
    }

    pub(in super::super) fn from_ready_with_cache(
        me: String,
        ready: &Value,
        names: Arc<RwLock<Names>>,
        cached_servers: &[MarkedServer],
        cached_unreads: Option<&icebreak_discord_proto::unread::SavedUnreads>,
    ) -> Self {
        let mut tracker = Self {
            me,
            session: ready["session_id"].as_str().map(str::to_owned),
            premium: premium_type(&ready["user"]),
            mfa: ready["user"]["mfa_enabled"].as_bool().unwrap_or_default(),
            email: ready["user"]["email"].is_string(),
            nsfw_allowed: ready["user"]["nsfw_allowed"].as_bool().unwrap_or_default(),
            nsfw_commands_in_dms: false,
            servers: ready::servers_with_cache(ready, cached_servers)
                .into_iter()
                .map(Arc::new)
                .collect(),
            published: HashMap::new(),
            emptied: HashMap::new(),
            kept: Kept::default(),
            names,
            voice: HashMap::new(),
            voice_gen: 0,
            voice_cache: None,
            voice_started: Arc::default(),
            heard: None,
            calls: HashMap::new(),
            my_roles: HashMap::new(),
            my_pending: HashMap::new(),
            my_member_flags: HashMap::new(),
            unreads: Unreads::from_ready_with_cache(ready, cached_unreads),
            private: Vec::new(),
            private_users: HashSet::new(),
            presences: HashMap::new(),
            friends: Vec::new(),
            friend_set: HashSet::new(),
            blocked: Vec::new(),
            ignored: Vec::new(),
            nicknames: HashMap::new(),
            friends_since: HashMap::new(),
            server_list: Arc::default(),
            folders: Arc::default(),
            favorites: Arc::default(),
            status: "online".into(),
            custom_status: None,
            afk_timeout: settings::AFK_TIMEOUT,
            // As in Discord's apps, until the settings say otherwise.
            show_game: true,
            connections_changed: 0,
            status_settings: None,
            privacy: Arc::default(),
            playing: None,
            here: Vec::new(),
            elsewhere: Vec::new(),
            own_activities: Default::default(),
            soundboard_volume: None,
            join_sounds: Arc::from([]),
            requests: HashMap::new(),
            previews: HashMap::new(),
            previews_asked: HashSet::new(),
            streams: HashMap::new(),
            viewing: None,
            beside: None,
        };
        for server in &tracker.servers {
            tracker.unreads.register_server(server);
        }
        tracker.sessions(&ready["sessions"]);
        tracker.sort_servers();
        if let Some(encoded) = ready["user_settings_proto"].as_str() {
            tracker.settings(encoded);
        }
        for relationship in ready["relationships"].as_array().into_iter().flatten() {
            tracker.relationship(relationship);
        }
        {
            let mut names = tracker.write_names();
            names.learn_user(&ready["user"]);
            for user in ready["users"].as_array().into_iter().flatten() {
                names.learn_user(user);
            }
        }
        for channel in ready["private_channels"].as_array().into_iter().flatten() {
            tracker.put_private(channel);
        }
        tracker.learn_members(&ready["guilds"], &ready["merged_members"]);
        tracker.guild_voice_states(&Event::Ready, &ready["guilds"]);
        tracker
    }

    /// Keeps what `earlier` knew of servers READY gave as unavailable, as it
    /// gives only their ids.
    pub(in super::super) fn keep_unavailable(&mut self, earlier: &[MarkedServer]) {
        for server in self.servers.iter_mut().filter(|server| server.unavailable) {
            if let Some(known) = earlier.iter().find(|known| known.id == server.id) {
                let mut known = Server::clone(&known.server);
                known.unavailable = true;
                // The snapshot's copy of a server carries a timeout.
                known.my_timeout = None;
                self.unreads.register_server(&known);
                *server = Arc::new(known);
            }
        }
        self.sort_servers();
    }

    /// Keeps the thread `channel` of `guild`, on screen, if `earlier` knew
    /// it and READY, which lists only the threads this account is in,
    /// didn't.
    pub(in super::super) fn keep_thread(
        &mut self,
        earlier: &[MarkedServer],
        guild: &str,
        channel: &str,
    ) {
        let Some(thread) = earlier
            .iter()
            .find(|server| server.id == guild)
            .and_then(|server| server.threads.iter().find(|thread| thread.id == channel))
        else {
            return;
        };
        if let Some(server) = self.server_mut(guild)
            && server.channel(channel).is_none()
        {
            let mut thread = thread.clone();
            if let Some(details) = thread.thread.as_deref_mut() {
                details.leave();
            }
            // READY keeps newest first. Preserve the old stable order for equal keys.
            let id = thread.id.parse::<u64>().unwrap_or(0);
            let threads = Arc::make_mut(&mut server.threads);
            let at = threads.partition_point(|known| known.id.parse::<u64>().unwrap_or(0) >= id);
            threads.insert(at, thread);
            self.unreads.register_channel(guild, channel);
        }
    }

    /// Learns of a thread from its channel object.
    pub(in super::super) fn put_thread(&mut self, guild: &str, thread: &Value) {
        self.unreads.learn_thread_for(guild, thread);
        if let Some(server) = self.server_mut(guild) {
            server.put_thread(thread);
        }
    }

    /// Puts a server's channels and categories where `placements` say,
    /// giving where they were.
    pub(in super::super) fn place(
        &mut self,
        guild: &str,
        placements: &[ready::Placement],
    ) -> Vec<ready::Placement> {
        self.server_mut(guild)
            .map(|server| server.place(placements))
            .unwrap_or_default()
    }

    /// Applies one dispatched event; returns whether anything visible changed.
    pub(in super::super) fn apply(&mut self, event: &Event, data: &Value) -> bool {
        let unreads = self.unreads.apply(event, data, &self.me, &self.my_roles);
        self.apply_servers(event, data) || unreads
    }

    /// Takes in the list of this account's sessions; returns whether what it
    /// shows it doing changed.
    pub(super) fn sessions(&mut self, sessions: &Value) -> bool {
        self.elsewhere =
            icebreak_discord_proto::activity::elsewhere(sessions, self.session.as_deref());
        self.own_activities_changed()
    }

    /// Takes in what this session sends Discord it's doing; returns whether
    /// what the account shows changed.
    pub(in super::super) fn shows_here(&mut self, activities: &Value) -> bool {
        self.here = activities.as_array().cloned().unwrap_or_default();
        self.own_activities_changed()
    }

    pub(super) fn own_activities_changed(&mut self) -> bool {
        let shown = icebreak_discord_proto::activity::own(&self.here, &self.elsewhere);
        let changed = shown != self.own_activities;
        if changed {
            self.own_activities = shown;
        }
        changed
    }
}
