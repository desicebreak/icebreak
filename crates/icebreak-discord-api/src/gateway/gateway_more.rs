use super::*;

impl Gateway {
    /// Connects and identifies with `presence`, see
    /// [`icebreak_discord_proto::settings::presence`], returning the gateway and the READY
    /// payload. Refuses with [`TooManyIdentifies`] when `reconnects` has
    /// identified too often.
    pub async fn connect(
        token: &str,
        presence: Value,
        client_state: Value,
        reconnects: &mut Reconnects,
    ) -> Result<(Self, Value)> {
        let test_server = client::test_server();
        let url = match test_server {
            Some(server) => {
                let server = server
                    .replacen("https://", "wss://", 1)
                    .replacen("http://", "ws://", 1);
                format!("{server}{QUERY}")
            }
            None => format!("{URL}{QUERY}"),
        };
        let limiter = Limiter::new(SEND_LIMIT, SEND_WINDOW);
        let (mut gateway, ready) =
            Self::connect_to(&url, token, presence, client_state, reconnects, limiter).await?;
        if test_server.is_none() {
            gateway.voice_ranking =
                Some(icebreak_discord_voice_net::voice_regions::Ranking::start());
        }
        Ok((gateway, ready))
    }

    /// Connects as [`Self::connect`] does, to a fake Discord at `url`.
    #[cfg(test)]
    pub(crate) async fn connect_at(url: &str, presence: Value) -> Result<(Self, Value)> {
        let limiter = Limiter::new(SEND_LIMIT, SEND_WINDOW);
        Self::connect_to(
            url,
            "token",
            presence,
            json!({"guild_versions": {}}),
            &mut Reconnects::default(),
            limiter,
        )
        .await
    }

    pub(super) async fn connect_to(
        url: &str,
        token: &str,
        presence: Value,
        client_state: Value,
        reconnects: &mut Reconnects,
        limiter: Limiter,
    ) -> Result<(Self, Value)> {
        let mut connection = Connection {
            socket: open(url).await?,
            inflater: Inflater::default(),
            sequence: None,
            interval: Duration::from_secs(40),
            next_heartbeat: Instant::now(),
            acked: true,
            token: token.to_owned(),
            session_id: None,
            resume_url: None,
            limiter,
            presences: Limiter::new(PRESENCE_LIMIT, presence_window()),
            presence: None,
            resumes: 0,
        };
        connection.greeted().await?;
        reconnects.identify(Instant::now())?;
        let identify = json!({
            "token": token,
            "capabilities": CAPABILITIES,
            "properties": client::properties(),
            "presence": presence,
            "compress": false,
            "client_state": client_state,
        });
        connection.write(IDENTIFY, &identify).await?;

        let (commands, commands_received) = mpsc::unbounded_channel();
        let (events_sent, events) = mpsc::unbounded_channel();
        let task = tokio::spawn(connection.run(commands_received, events_sent));
        let mut gateway = Self {
            commands,
            events,
            task,
            members_held: HashMap::new(),
            voice_regions: Vec::new(),
            voice_ranking: None,
        };
        loop {
            let event = gateway.next().await?;
            if event.event == Event::Ready {
                gateway.voice_regions = event.data["geo_ordered_rtc_regions"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .filter(|region| !region.is_empty())
                    .map(str::to_owned)
                    .collect();
                return Ok((gateway, event.data));
            }
        }
    }

    /// Queues a command, which goes when Discord's send limit allows,
    /// after resuming the session if the connection was lost.
    pub(super) async fn send(&mut self, op: u64, data: Value) -> Result<()> {
        if self.commands.send(Command::Send(op, data)).is_ok() {
            return Ok(());
        }
        Err(self.ended().await)
    }

    /// The error that ended the session, once its task stopped.
    pub(super) async fn ended(&mut self) -> anyhow::Error {
        while let Some(event) = self.events.recv().await {
            if let Err(error) = event {
                return error;
            }
        }
        anyhow!("the Discord gateway connection stopped")
    }

    /// Tells Discord this session's status and activities.
    pub async fn update_presence(&mut self, presence: Value) -> Result<()> {
        self.send(PRESENCE_UPDATE, presence).await
    }

    /// Joins a voice channel or call muted, as [`Self::update_voice_state`]
    /// does.
    pub async fn join_voice(&mut self, guild_id: Option<&str>, channel_id: &str) -> Result<()> {
        self.update_voice_state(guild_id, Some(channel_id), true, false, false)
            .await
    }

    /// Joins, changes the published voice state, or leaves with no channel.
    /// While in a channel it names the regions this account would rather
    /// use, as Discord's client does on each such update.
    pub async fn update_voice_state(
        &mut self,
        guild_id: Option<&str>,
        channel_id: Option<&str>,
        self_mute: bool,
        self_deaf: bool,
        self_video: bool,
    ) -> Result<()> {
        let mut data = voice_state(guild_id, channel_id, self_mute, self_deaf, self_video);
        if channel_id.is_some() {
            self.prefer_regions(&mut data);
        }
        self.send(VOICE_STATE_UPDATE, data).await
    }

    /// Adds the measured ranking, then READY's geographic order for the
    /// regions it lacks, without waiting for a measurement.
    pub(super) fn prefer_regions(&self, data: &mut Value) {
        let mut set_regions = |measured: Option<&[String]>| {
            let regions: Vec<_> = match measured {
                Some(measured) => measured
                    .iter()
                    .chain(
                        self.voice_regions
                            .iter()
                            .filter(|region| !measured.contains(region)),
                    )
                    .collect(),
                None => self.voice_regions.iter().collect(),
            };
            if let Some(first) = regions.first() {
                data["preferred_region"] = json!(first);
                data["preferred_regions"] = json!(regions);
            }
            tracing::trace!(
                measured = measured.is_some(),
                ?regions,
                "preferring Discord voice regions"
            );
        };
        if self.voice_ranking.is_some() {
            icebreak_discord_voice_net::voice_regions::with_regions(set_regions);
        } else {
            set_regions(None);
        }
    }

    /// Subscribes to a server while one of its channels is on screen, as the
    /// web client does. Large servers send their messages only to subscribers.
    /// With a channel, Discord also sends that channel's member list, the
    /// ranges of rows given (see [`icebreak_discord_proto::member_list::ranges`]), as
    /// GUILD_MEMBER_LIST_UPDATE.
    pub async fn subscribe(
        &mut self,
        guild_id: &str,
        list: Option<(&str, &[[usize; 2]])>,
    ) -> Result<()> {
        let mut subscription = json!({
            "typing": true,
            "activities": true,
            "threads": true,
        });
        if let Some((channel, ranges)) = list {
            subscription["channels"] = json!({channel: ranges});
        }
        self.send(
            GUILD_SUBSCRIPTIONS_BULK,
            json!({"subscriptions": {guild_id: subscription}}),
        )
        .await
    }

    /// Starts sharing to the voice channel this account is in, or with no
    /// server, the DM call. Discord answers with STREAM_CREATE and then
    /// STREAM_SERVER_UPDATE.
    pub async fn create_stream(&mut self, guild_id: Option<&str>, channel_id: &str) -> Result<()> {
        self.send(
            STREAM_CREATE,
            json!({
                "type": if guild_id.is_some() { "guild" } else { "call" },
                "guild_id": guild_id,
                "channel_id": channel_id,
                "preferred_region": null,
            }),
        )
        .await
    }

    /// Starts watching someone's stream, answered like [`Self::create_stream`].
    pub async fn watch_stream(&mut self, stream_key: &str) -> Result<()> {
        self.send(STREAM_WATCH, json!({"stream_key": stream_key}))
            .await
    }

    /// Ends this account's own stream, or stops watching someone else's.
    pub async fn delete_stream(&mut self, stream_key: &str) -> Result<()> {
        self.send(STREAM_DELETE, json!({"stream_key": stream_key}))
            .await
    }

    pub async fn pause_stream(&mut self, stream_key: &str, paused: bool) -> Result<()> {
        self.send(
            STREAM_SET_PAUSED,
            json!({"stream_key": stream_key, "paused": paused}),
        )
        .await
    }

    /// Asks for these servers' soundboard sounds, which Discord sends as one
    /// SOUNDBOARD_SOUNDS for each.
    pub async fn request_soundboard_sounds(&mut self, guild_ids: &[String]) -> Result<()> {
        self.send(REQUEST_SOUNDBOARD_SOUNDS, json!({"guild_ids": guild_ids}))
            .await
    }

    /// Asks when the session of each of a server's busy voice channels
    /// started, as the web client does when the server opens. Discord
    /// answers with CHANNEL_INFO, and says when one starts or ends with
    /// VOICE_CHANNEL_START_TIME_UPDATE. It asks for the channels' statuses
    /// too, unused, as the web client always asks for both.
    pub async fn request_channel_info(&mut self, guild_id: &str) -> Result<()> {
        self.send(
            REQUEST_CHANNEL_INFO,
            json!({"guild_id": guild_id, "fields": ["status", "voice_start_time"]}),
        )
        .await
    }

    /// Whether Discord asked Icebreak to wait before asking about `guild_id`'s
    /// members again; requests until then aren't sent.
    pub fn members_held(&mut self, guild_id: &str) -> bool {
        let now = Instant::now();
        self.members_held.retain(|_, until| *until > now);
        self.members_held.contains_key(guild_id)
    }

    /// Asks for these members' server profiles, which arrive as GUILD_MEMBERS_CHUNK.
    pub async fn request_members(
        &mut self,
        guild_id: &str,
        user_ids: &[String],
        nonce: Option<&str>,
        presences: bool,
    ) -> Result<()> {
        if self.members_held(guild_id) {
            return Ok(());
        }
        let mut request =
            json!({"guild_id": [guild_id], "user_ids": user_ids, "presences": presences});
        if let Some(nonce) = nonce {
            request["nonce"] = nonce.into();
        }
        self.send(REQUEST_GUILD_MEMBERS, request).await
    }

    /// Asks for up to `limit` members whose names start with `query`; they arrive as a
    /// GUILD_MEMBERS_CHUNK carrying `nonce`.
    pub async fn search_members(
        &mut self,
        guild_id: &str,
        query: &str,
        limit: u64,
        nonce: &str,
    ) -> Result<()> {
        if self.members_held(guild_id) {
            return Ok(());
        }
        self.send(
            REQUEST_GUILD_MEMBERS,
            json!({
                "guild_id": [guild_id],
                "query": query,
                "limit": limit,
                "presences": false,
                "nonce": nonce,
            }),
        )
        .await
    }

    /// The next dispatched event; an error ends the session.
    pub async fn next(&mut self) -> Result<Dispatch> {
        let dispatch = match self.events.recv().await {
            Some(event) => event?,
            None => return Err(anyhow!("the Discord gateway connection stopped")),
        };
        if dispatch.event == Event::RateLimited {
            self.rate_limited(&dispatch.data);
        }
        Ok(dispatch)
    }

    /// Discord refused a command for being sent too often. Only member
    /// requests are limited this way, per server; Icebreak holds them back for
    /// as long as Discord asks.
    pub(super) fn rate_limited(&mut self, data: &Value) {
        let opcode = data["opcode"].as_u64();
        let wait = data["retry_after"].as_f64().unwrap_or(0.0);
        tracing::warn!(
            ?opcode,
            wait,
            "Discord's gateway asked Icebreak to slow down"
        );
        if opcode != Some(REQUEST_GUILD_MEMBERS) {
            return;
        }
        let Some(guild) = data["meta"]["guild_id"].as_str() else {
            return;
        };
        let wait = icebreak_discord_proto::limits::sent_seconds(
            wait,
            Duration::from_secs(1),
            MEMBERS_HELD,
        );
        self.members_held
            .insert(guild.to_owned(), Instant::now() + wait);
    }

    /// Closes the connection, which ends the session.
    pub async fn close(mut self) {
        if self.commands.send(Command::Close).is_ok() {
            let _ = timeout(IO_TIMEOUT, &mut self.task).await;
        }
    }
}

/// Keeps commands under Discord's limit on what a connection sends.
pub(super) struct Limiter {
    pub(super) limit: usize,
    pub(super) window: Duration,
    /// When the commands of the last window went.
    pub(super) sent: VecDeque<Instant>,
}

impl Limiter {
    pub(super) fn new(limit: usize, window: Duration) -> Self {
        Self {
            limit,
            window,
            sent: VecDeque::new(),
        }
    }

    /// When the next command may go.
    pub(super) fn free_at(&mut self, now: Instant) -> Instant {
        while self
            .sent
            .front()
            .is_some_and(|sent| now.duration_since(*sent) >= self.window)
        {
            self.sent.pop_front();
        }
        match self.sent.front() {
            Some(oldest) if self.sent.len() >= self.limit => *oldest + self.window,
            _ => now,
        }
    }
}

/// One connection to the gateway, and the session it carries on.
pub(super) struct Connection {
    pub(super) socket: Socket,
    pub(super) inflater: Inflater,
    pub(super) sequence: Option<u64>,
    pub(super) interval: Duration,
    pub(super) next_heartbeat: Instant,
    /// Discord acknowledged the last heartbeat; a connection that stops
    /// answering is dead, and resumes.
    pub(super) acked: bool,
    pub(super) token: String,
    /// The session, and where it resumes, from READY.
    pub(super) session_id: Option<String>,
    pub(super) resume_url: Option<String>,
    pub(super) limiter: Limiter,
    /// Presence updates, which Discord allows 5 of in 20 seconds; the
    /// latest waits, replacing any before it, while that's used up.
    pub(super) presences: Limiter,
    pub(super) presence: Option<Value>,
    /// Resumes tried since Discord last confirmed one.
    pub(super) resumes: u32,
}
