use super::*;

impl Watch {
    pub(super) async fn run(mut self) {
        let mut backoff = Backoff::default();
        loop {
            if self.connection(&mut backoff).await == Err(Failed::Stop) {
                self.show(None);
                return;
            }
            if backoff.fails == 0 {
                tracing::info!("Spotify's connection ended; reconnecting");
            }
            tokio::time::sleep(backoff.fail()).await;
        }
    }

    pub(super) fn show(&mut self, activity: Option<Value>) {
        if activity.is_none() {
            self.player = Player::default();
        }
        self.ends = self
            .player
            .ends_in
            .map(|left| Instant::now() + left + self.endpoints.grace);
        let _ = self.found.send((self.slot, activity.map(Arc::new)));
    }

    pub(super) fn apply(&mut self, state: &Value) {
        let activity = self.player.apply(&self.me, state, now_ms());
        self.show(activity);
    }

    /// One connection of the dealer socket: as Discord's client does, the
    /// player comes first, which also finds out if the token still works.
    pub(super) async fn connection(&mut self, backoff: &mut Backoff) -> Result<(), Failed> {
        self.poll().await?;
        let token = self.token.as_deref().ok_or(Failed::NoToken)?;
        let url = format!("{}/?access_token={token}", self.endpoints.dealer);
        match open(url).await {
            Ok(socket) => self.listen(socket, backoff).await,
            Err(status) => {
                if status == Some(StatusCode::UNAUTHORIZED) {
                    self.token = None;
                }
                Ok(())
            }
        }
    }

    pub(super) async fn listen(
        &mut self,
        socket: Socket,
        backoff: &mut Backoff,
    ) -> Result<(), Failed> {
        let (mut write, mut read) = socket.split();
        let ping_every = self.endpoints.ping;
        let mut pings = tokio::time::interval_at(Instant::now() + ping_every, ping_every);
        pings.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut heard = Instant::now();
        let mut subscribing = JoinSet::new();
        // When a device change may ask for the player next, and whether one
        // waits to.
        let mut devices_free = Instant::now();
        let mut devices_due = None;
        loop {
            tokio::select! {
                _ = pings.tick() => {
                    // A socket that heard nothing for three pings is gone.
                    // Discord's client sends the dealer's own ping, which it
                    // answers with a pong; the socket's ping is answered by
                    // any server that still reads.
                    if heard.elapsed() >= ping_every * 3 {
                        return Ok(());
                    }
                    let ping = json!({"type": "ping"}).to_string();
                    if write.send(Message::text(ping)).await.is_err()
                        || write.send(Message::Ping(Vec::new().into())).await.is_err()
                    {
                        return Ok(());
                    }
                }
                message = read.next() => {
                    heard = Instant::now();
                    let text = match message {
                        Some(Ok(Message::Text(text))) => text,
                        Some(Ok(Message::Close(_)) | Err(_)) | None => return Ok(()),
                        Some(Ok(_)) => continue,
                    };
                    let Ok(message) = serde_json::from_str::<Value>(text.as_str()) else {
                        continue;
                    };
                    if message["type"] != "message" {
                        continue;
                    }
                    if let Some(id) = message["uri"].as_str().and_then(|uri| uri.strip_prefix(CONNECTION)) {
                        let token = self.token.clone().ok_or(Failed::NoToken)?;
                        // The id comes encoded for an address, as it goes.
                        let url = format!("{}/me/notifications/player?connection_id={id}", self.endpoints.api);
                        subscribing.spawn(subscribe(self.http.clone(), url, token));
                        continue;
                    }
                    for event in events(&message) {
                        match event["type"].as_str() {
                            Some("PLAYER_STATE_CHANGED") if !event["event"]["state"].is_null() => {
                                self.apply(&event["event"]["state"]);
                            }
                            Some("DEVICE_STATE_CHANGED") => {
                                let now = Instant::now();
                                if now >= devices_free {
                                    devices_free = now + DEVICES_THROTTLE;
                                    self.poll().await?;
                                } else {
                                    devices_due = Some(devices_free);
                                }
                            }
                            _ => {}
                        }
                    }
                }
                Some(subscribed) = subscribing.join_next() => {
                    // Without it the socket says nothing, so it's replaced.
                    if !subscribed.unwrap_or(false) {
                        tracing::warn!("Spotify refused to send its player's changes");
                        return Ok(());
                    }
                    backoff.succeed();
                    tracing::debug!("Following Spotify's player");
                }
                () = tokio::time::sleep_until(devices_due.unwrap_or_else(Instant::now)), if devices_due.is_some() => {
                    devices_due = None;
                    devices_free = Instant::now() + DEVICES_THROTTLE;
                    self.poll().await?;
                }
                () = tokio::time::sleep_until(self.ends.unwrap_or_else(Instant::now)), if self.ends.is_some() => {
                    self.show(None);
                }
            }
        }
    }

    /// Asks what's playing now. As in Discord's client, nothing playing and
    /// a failure both show nothing.
    pub(super) async fn poll(&mut self) -> Result<(), Failed> {
        let url = format!(
            "{}/me/player?additional_types=track%2Cepisode",
            self.endpoints.api
        );
        let state = match self.get(&url).await {
            Ok(response) => body(response).await,
            Err(Failed::Spotify) => Value::Null,
            Err(failed) => {
                self.show(None);
                return Err(failed);
            }
        };
        self.apply(&state);
        Ok(())
    }

    /// Asks Spotify with the token. As in Discord's client, a 401 asks
    /// Discord for a new one and tries once more; that is the only time a
    /// token is renewed, as its age isn't known.
    pub(super) async fn get(&mut self, url: &str) -> Result<Response, Failed> {
        if self.token.is_none() {
            self.new_token().await?;
        }
        let mut renewed = false;
        loop {
            let token = self.token.as_deref().ok_or(Failed::NoToken)?;
            let response = self
                .http
                .get(url)
                .bearer_auth(token)
                .send()
                .await
                .map_err(|error| {
                    let error = error.without_url();
                    tracing::warn!(%error, "couldn't reach Spotify");
                    Failed::Spotify
                })?;
            let status = response.status();
            if status.is_success() {
                return Ok(response);
            }
            if renewed || status != StatusCode::UNAUTHORIZED {
                tracing::warn!(%status, "Spotify refused a request");
                return Err(Failed::Spotify);
            }
            self.new_token().await?;
            renewed = true;
        }
    }

    pub(super) async fn new_token(&mut self) -> Result<(), Failed> {
        self.token = None;
        let error = match self.api.spotify_access_token(&self.id).await {
            Ok(token) => {
                self.token = Some(token);
                return Ok(());
            }
            Err(error) => error,
        };
        if api::code(&error) == Some(REVOKED) {
            return Err(Failed::Stop);
        }
        tracing::warn!(%error, "Discord gave no Spotify token");
        // Asking again wouldn't change a refusal, and refusals count against
        // everything else Icebreak asks of Discord.
        match error.downcast_ref::<Refused>() {
            Some(Refused(status))
                if status.is_client_error() && *status != StatusCode::TOO_MANY_REQUESTS =>
            {
                Err(Failed::Stop)
            }
            _ => Err(Failed::NoToken),
        }
    }
}

/// The events a dealer message carries.
pub(super) fn events(message: &Value) -> impl Iterator<Item = &Value> {
    message["payloads"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|payload| payload["events"].as_array().into_iter().flatten())
}

/// Opens the dealer socket, trusting what HTTPS and Discord's own sockets
/// trust: tokio-tungstenite's `connect_async` has no certificates of its own
/// here, so it can't open a `wss://` address at all. An error gives Spotify's
/// refusal; the log gives why it failed, but never the address, which holds
/// the token.
pub(super) async fn open(url: String) -> Result<Socket, Option<StatusCode>> {
    let mut request = url.into_client_request().map_err(|_| None)?;
    let headers = request.headers_mut();
    headers.insert(
        header::USER_AGENT,
        HeaderValue::from_static(client::user_agent()),
    );
    headers.insert(
        header::ORIGIN,
        HeaderValue::from_static("https://discord.com"),
    );
    match timeout(REQUEST_TIMEOUT, websocket::connect(request)).await {
        Ok(Ok((socket, _))) => Ok(socket),
        Ok(Err(error)) => match *error {
            tungstenite::Error::Http(response) => {
                let status = response.status();
                tracing::warn!(%status, "Spotify refused its socket");
                Err(StatusCode::from_u16(status.as_u16()).ok())
            }
            // A URL error may quote the address.
            tungstenite::Error::Url(_) => {
                tracing::warn!("couldn't reach Spotify's socket: a bad address");
                Err(None)
            }
            error => {
                tracing::warn!(%error, "couldn't reach Spotify's socket");
                Err(None)
            }
        },
        Err(_) => {
            tracing::warn!("couldn't reach Spotify's socket: no answer in time");
            Err(None)
        }
    }
}

/// Asks Spotify to send the player's changes down this connection, trying
/// as often as Discord's client does.
pub(super) async fn subscribe(http: Client, url: String, token: String) -> bool {
    for attempt in 0..SUBSCRIBE_TRIES {
        if attempt > 0 {
            tokio::time::sleep(SUBSCRIBE_WAIT).await;
        }
        let answer = http.put(&url).bearer_auth(&token).send().await;
        if answer.is_ok_and(|answer| {
            answer.status().is_success() && answer.status() != StatusCode::ACCEPTED
        }) {
            return true;
        }
    }
    false
}

/// A response's JSON, or null for an empty one: Spotify's 204 for no player.
pub(super) async fn body(response: Response) -> Value {
    match response.bytes().await {
        Ok(body) => serde_json::from_slice(&body).unwrap_or_default(),
        Err(_) => Value::Null,
    }
}

pub(super) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

/// Reconnecting's waits, as Discord's client grows them: half a second at
/// first, growing by up to twice itself at random, up to a minute.
pub(super) struct Backoff {
    pub(super) current: Duration,
    pub(super) fails: u32,
}

pub(super) const BACKOFF_MIN: Duration = Duration::from_millis(500);

pub(super) const BACKOFF_MAX: Duration = Duration::from_secs(60);

impl Default for Backoff {
    fn default() -> Self {
        Self {
            current: BACKOFF_MIN,
            fails: 0,
        }
    }
}

impl Backoff {
    pub(super) fn fail(&mut self) -> Duration {
        self.fails += 1;
        let grown = self.current.mul_f64(2.0 * rand::random::<f64>());
        self.current = (self.current + grown).min(BACKOFF_MAX);
        self.current
    }

    pub(super) fn succeed(&mut self) {
        *self = Self::default();
    }
}

/// What's playing on the link, between player states.
#[derive(Default)]
pub(super) struct Player {
    /// When the song started, in Unix milliseconds.
    pub(super) start_ms: Option<u64>,
    /// How long is left of it.
    pub(super) ends_in: Option<Duration>,
}

impl Player {
    /// The activity for a player state, in Discord's client's words: none
    /// unless it plays a song or an episode. `me` is this Discord account,
    /// whose party it is.
    pub(super) fn apply(&mut self, me: &str, state: &Value, now_ms: u64) -> Option<Value> {
        let activity = self.activity(me, state, now_ms);
        if activity.is_none() {
            *self = Self::default();
        }
        activity
    }

    pub(super) fn activity(&mut self, me: &str, state: &Value, now_ms: u64) -> Option<Value> {
        // A private session is one the account asked Spotify not to share.
        if state["is_playing"] != true || state["device"]["is_private_session"] == true {
            return None;
        }
        let item = &state["item"];
        let duration = item["duration_ms"].as_u64()?;
        let (id, album, single, artists): (_, _, _, Vec<&Value>) = match item["type"].as_str()? {
            "track" => (
                // A song relinked for this market keeps the id it was asked for by.
                item["linked_from"]["id"].as_str().or(item["id"].as_str()),
                &item["album"],
                item["album"]["type"] == "single",
                item["artists"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|artist| !artist["id"].is_null() && !artist["name"].is_null())
                    .take(ARTISTS)
                    .collect(),
            ),
            "episode" => (item["id"].as_str(), &item["show"], false, Vec::new()),
            _ => return None,
        };
        let position = state["progress_ms"].as_u64().unwrap_or(0);
        let started = now_ms.saturating_sub(position);
        let start = match self.start_ms {
            Some(start) if start.abs_diff(started) <= SAME_PLAY_MS => start,
            _ => started,
        };
        self.start_ms = Some(start);
        self.ends_in = Some(Duration::from_millis(duration.saturating_sub(position)));

        let mut assets = json!({});
        if let Some(cover) = album["images"][0]["url"].as_str().and_then(cover_id) {
            assets["large_image"] = json!(format!("spotify:{cover}"));
        }
        if !single {
            assets["large_text"] = json!(clip(album["name"].as_str().unwrap_or_default()));
        }
        let mut activity = json!({
            "type": 2,
            "name": "Spotify",
            "assets": assets,
            "details": clip(item["name"].as_str().unwrap_or_default()),
            "timestamps": {"start": start, "end": start + duration},
            "party": {"id": format!("spotify:{me}")},
        });
        if !artists.is_empty() {
            let names: Vec<String> = artists
                .iter()
                .map(|artist| artist["name"].as_str().unwrap_or_default().replace(';', ""))
                .collect();
            activity["state"] = json!(clip(&names.join("; ")));
        }
        // A local file isn't on Spotify for anyone to play along with.
        if item["is_local"] != true {
            if let Some(id) = id {
                activity["sync_id"] = json!(id);
            }
            activity["flags"] = json!(FLAG_PLAY | FLAG_SYNC);
            let mut metadata = json!({
                "album_id": album["id"].as_str().unwrap_or_default(),
                "artist_ids": artists.iter().map(|artist| &artist["id"]).collect::<Vec<_>>(),
                "type": item["type"],
                "button_urls": [],
            });
            // Discord's client also gives a public playlist, which takes a
            // request of its own to tell from a private one.
            if state["context"]["type"] == "album"
                && let Some(context) = state["context"]["uri"].as_str()
            {
                metadata["context_uri"] = json!(context);
            }
            activity["metadata"] = metadata;
        }
        Some(activity)
    }
}

/// Text for an activity, as Discord's client cuts it: past 128 of
/// JavaScript's characters, to 125 and an ellipsis.
pub(super) fn clip(text: &str) -> String {
    if text.encode_utf16().count() <= LONGEST {
        return text.to_owned();
    }
    let mut left = LONGEST - 3;
    let cut: String = text
        .chars()
        .take_while(|letter| {
            let fits = letter.len_utf16() <= left;
            left = left.saturating_sub(letter.len_utf16());
            fits
        })
        .collect();
    cut + "..."
}

/// What a plugin asks of the linked Spotify's player, through Icebreak.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// What plays now.
    Now,
    Play,
    Pause,
    Next,
    Previous,
    /// To this many milliseconds into what plays.
    Seek(u64),
    /// 0 to 100.
    Volume(u8),
    Shuffle(bool),
    /// `off`, `track` or `context`.
    Repeat(String),
}
