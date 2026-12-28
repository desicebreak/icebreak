use super::*;

impl Connection {
    /// Carries the session until the gateway closes it or it ends; then
    /// passes on why.
    pub(super) async fn run(
        mut self,
        mut commands: mpsc::UnboundedReceiver<Command>,
        events: mpsc::UnboundedSender<Result<Dispatch>>,
    ) {
        // A command waiting for the send limit, or for the connection to
        // resume.
        let mut held = None;
        // The device's network, which a phone moves between.
        let mut link = device_link();
        loop {
            let lost = match self
                .serve(&mut commands, &events, &mut held, &mut link)
                .await
            {
                Ok(()) => return,
                Err(error) => error,
            };
            if let Err(error) = self.resume(lost, &mut link).await {
                let _ = events.send(Err(error));
                return;
            }
        }
    }

    /// Sends commands and heartbeats and passes on events until the gateway
    /// closes the connection, or it's lost.
    pub(super) async fn serve(
        &mut self,
        commands: &mut mpsc::UnboundedReceiver<Command>,
        events: &mpsc::UnboundedSender<Result<Dispatch>>,
        held: &mut Option<(u64, Value)>,
        link: &mut link::Watch,
    ) -> Result<()> {
        loop {
            let now = Instant::now();
            let free_at = self.limiter.free_at(now);
            let presence_at = self.presences.free_at(now).max(free_at);
            tokio::select! {
                () = tokio::time::sleep_until(self.next_heartbeat) => {
                    if !self.acked {
                        bail!("Discord's gateway stopped answering heartbeats");
                    }
                    self.write(HEARTBEAT, &json!(self.sequence)).await?;
                    self.acked = false;
                    self.next_heartbeat += self.interval;
                }
                // The network moved under the connection: ask whether it
                // still answers, rather than wait out the heartbeat.
                online = link.changed() => if online {
                    self.write(HEARTBEAT, &json!(self.sequence)).await?;
                    self.acked = false;
                    self.next_heartbeat = Instant::now() + PROBE;
                },
                () = tokio::time::sleep_until(free_at), if held.is_some() => {
                    if let Some((op, data)) = held.as_ref() {
                        self.write(*op, data).await?;
                    }
                    *held = None;
                }
                () = tokio::time::sleep_until(presence_at), if self.presence.is_some() => {
                    if let Some(presence) = self.presence.take() {
                        self.presences.sent.push_back(Instant::now());
                        self.write(PRESENCE_UPDATE, &presence).await?;
                    }
                }
                command = commands.recv(), if held.is_none() => match command {
                    Some(Command::Send(PRESENCE_UPDATE, data)) => self.presence = Some(data),
                    Some(Command::Send(op, data)) => {
                        if free_at > Instant::now() {
                            tracing::warn!("holding back a gateway command to stay under Discord's limit");
                        }
                        *held = Some((op, data));
                    }
                    Some(Command::Close) | None => {
                        let _ = timeout(IO_TIMEOUT, self.socket.close(None)).await;
                        return Ok(());
                    }
                },
                message = self.receive() => {
                    if let Some(dispatch) = self.handle(message?).await? {
                        let _ = events.send(Ok(dispatch));
                    }
                }
            }
        }
    }

    /// Acts on a message from the gateway, returning it if it's an event.
    pub(super) async fn handle(&mut self, mut message: Value) -> Result<Option<Dispatch>> {
        if let Some(sequence) = message["s"].as_u64() {
            self.sequence = Some(sequence);
        }
        match message["op"].as_u64() {
            Some(DISPATCH) => {
                let event = Event::parse(message["t"].as_str().unwrap_or_default());
                let data = message.get_mut("d").map(Value::take).unwrap_or(Value::Null);
                match event {
                    Event::Ready => {
                        if let Some(token) = icebreak_discord_proto::ready::auth_token(&data) {
                            token.clone_into(&mut self.token);
                        }
                        self.session_id = data["session_id"].as_str().map(str::to_owned);
                        self.resume_url = data["resume_gateway_url"]
                            .as_str()
                            .filter(|url| secure(url))
                            .map(str::to_owned);
                    }
                    Event::Resumed => {
                        tracing::info!("resumed the Discord gateway session");
                        self.resumes = 0;
                    }
                    _ => {}
                }
                return Ok(Some(Dispatch { event, data }));
            }
            Some(HEARTBEAT) => self.write(HEARTBEAT, &json!(self.sequence)).await?,
            Some(HEARTBEAT_ACK) => self.acked = true,
            Some(RECONNECT) => bail!("Discord asked the gateway to reconnect"),
            // `d` says whether the session may resume.
            Some(INVALID_SESSION) if message["d"] == true => {
                bail!("Discord asked the gateway to resume")
            }
            Some(INVALID_SESSION) => {
                self.session_id = None;
                return Err(Invalidated.into());
            }
            _ => {}
        }
        Ok(None)
    }

    /// Sends a command on this connection, counting it against the send
    /// limit unless it's a heartbeat.
    pub(super) async fn write(&mut self, op: u64, data: &Value) -> Result<()> {
        if op != HEARTBEAT {
            self.limiter.sent.push_back(Instant::now());
        }
        let payload = json!({"op": op, "d": data}).to_string();
        timeout(IO_TIMEOUT, self.socket.send(Message::text(payload)))
            .await
            .context("Discord's gateway stopped taking commands")?
            .context("could not send to Discord's gateway")
    }

    /// Reads HELLO and sets the heartbeat from it.
    pub(super) async fn greeted(&mut self) -> Result<()> {
        let hello = timeout(IO_TIMEOUT, self.receive())
            .await
            .context("Discord's gateway didn't greet")??;
        if hello["op"] != HELLO {
            bail!("Discord's gateway didn't greet as expected");
        }
        let interval = hello["d"]["heartbeat_interval"]
            .as_u64()
            .context("Discord's gateway sent no heartbeat interval")?;
        self.interval = icebreak_discord_proto::limits::sent_seconds(
            interval as f64 / 1000.0,
            Duration::from_millis(100),
            Duration::from_secs(300),
        );
        // Discord asks for the first heartbeat after a random part of the interval.
        self.next_heartbeat = Instant::now() + self.interval.mul_f64(rand::random::<f64>());
        self.acked = true;
        Ok(())
    }

    /// Connects again and resumes the session after the connection was
    /// `lost`; Discord then replays what was missed, ending with RESUMED.
    /// Passes on `lost` when the session can't resume.
    pub(super) async fn resume(
        &mut self,
        lost: anyhow::Error,
        link: &mut link::Watch,
    ) -> Result<()> {
        let resumable = lost.downcast_ref::<Invalidated>().is_none()
            && !lost
                .downcast_ref::<Closed>()
                .is_some_and(Closed::ends_session);
        let (Some(session_id), Some(resume_url), true) =
            (self.session_id.clone(), self.resume_url.clone(), resumable)
        else {
            return Err(lost);
        };
        tracing::debug!(error = %lost, "resuming the Discord gateway session");
        let url = format!("{}{QUERY}", resume_url.trim_end_matches('/'));
        loop {
            if self.resumes >= RESUME_TRIES {
                return Err(lost.context("could not resume the gateway session"));
            }
            // A resume that didn't hold waits longer before the next.
            if self.resumes > 0 {
                let wait = RESUME_WAIT * 2u32.pow(self.resumes)
                    + rand::random_range(Duration::ZERO..RESUME_WAIT);
                tokio::time::sleep(wait).await;
            }
            // Without a network a try only fails; one is often back within
            // moments, as a phone leaves Wi-Fi.
            let _ = timeout(HANDOVER, link.wait_online()).await;
            self.resumes += 1;
            match self.reconnect(&url, &session_id).await {
                Ok(()) => return Ok(()),
                Err(error) => tracing::warn!(%error, "could not resume the gateway session"),
            }
        }
    }

    pub(super) async fn reconnect(&mut self, url: &str, session_id: &str) -> Result<()> {
        // Dropping the old connection without a close frame keeps the
        // session; a normal close would end it.
        self.socket = open(url).await?;
        self.inflater = Inflater::default();
        self.limiter.sent.clear();
        self.greeted().await?;
        let resume = json!({
            "token": self.token,
            "session_id": session_id,
            "seq": self.sequence,
        });
        self.write(RESUME, &resume).await
    }

    pub(super) async fn receive(&mut self) -> Result<Value> {
        loop {
            let message = self
                .socket
                .next()
                .await
                .ok_or_else(|| anyhow!("Discord closed the gateway"))?
                .context("lost the connection to Discord's gateway")?;
            match message {
                Message::Text(text) => {
                    return serde_json::from_str(&text)
                        .context("could not understand Discord's gateway");
                }
                Message::Binary(data) => {
                    if let Some(payload) = self.inflater.push(&data)? {
                        return Ok(payload);
                    }
                }
                Message::Close(frame) => {
                    let (code, reason) = frame
                        .map(|frame| (frame.code, frame.reason.to_string()))
                        .unwrap_or((CloseCode::Status, String::new()));
                    return Err(Closed {
                        code: u16::from(code),
                        reason,
                    }
                    .into());
                }
                _ => {}
            }
        }
    }
}

/// The gateway's zlib-stream compression: one zlib stream through the whole
/// connection, each payload ending with a sync flush, so a payload may come
/// in more than one message.
pub(super) struct Inflater {
    pub(super) zlib: flate2::Decompress,
    /// A payload's start, until its last message comes.
    pub(super) partial: Vec<u8>,
    pub(super) inflated: Vec<u8>,
}

/// The end of each payload: zlib's sync flush marker.
pub(super) const FLUSHED: [u8; 4] = [0x00, 0x00, 0xff, 0xff];

/// The most one payload may inflate to. READY is the largest, a few MiB on
/// an account in many servers.
pub(super) const MAX_PAYLOAD: usize = 256 << 20;

/// Buffers larger than this go after the payload that needed them, rather
/// than staying for the connection's life.
pub(super) const KEPT_BUFFER: usize = 256 << 10;

impl Default for Inflater {
    fn default() -> Self {
        Self {
            zlib: flate2::Decompress::new(true),
            partial: Vec::new(),
            inflated: Vec::new(),
        }
    }
}

impl Inflater {
    /// Takes the next message, returning the payload it completes.
    pub(super) fn push(&mut self, data: &[u8]) -> Result<Option<Value>> {
        let compressed = if self.partial.is_empty() && data.ends_with(&FLUSHED) {
            data
        } else {
            if self.partial.len() + data.len() > MAX_PAYLOAD {
                bail!("Discord's gateway sent too much at once");
            }
            self.partial.extend_from_slice(data);
            if !self.partial.ends_with(&FLUSHED) {
                return Ok(None);
            }
            &self.partial
        };
        let inflated = inflate(&mut self.zlib, compressed, &mut self.inflated);
        let payload = inflated.and_then(|()| {
            serde_json::from_slice(&self.inflated).context("could not understand Discord's gateway")
        });
        self.partial.clear();
        self.inflated.clear();
        for buffer in [&mut self.partial, &mut self.inflated] {
            if buffer.capacity() > KEPT_BUFFER {
                *buffer = Vec::new();
            }
        }
        payload.map(Some)
    }
}

/// Inflates all of `compressed` into `out`.
pub(super) fn inflate(
    zlib: &mut flate2::Decompress,
    mut compressed: &[u8],
    out: &mut Vec<u8>,
) -> Result<()> {
    loop {
        if out.len() == out.capacity() {
            if out.len() >= MAX_PAYLOAD {
                bail!("Discord's gateway sent too much at once");
            }
            out.reserve((compressed.len() * 4).clamp(16 << 10, MAX_PAYLOAD - out.len()));
        }
        let (read, written) = (zlib.total_in(), out.len());
        zlib.decompress_vec(compressed, out, flate2::FlushDecompress::Sync)
            .context("could not inflate what Discord's gateway sent")?;
        let used = (zlib.total_in() - read) as usize;
        compressed = &compressed[used..];
        let room = out.len() < out.capacity();
        // Done once the input is used up and zlib had room to spare.
        if compressed.is_empty() && room {
            return Ok(());
        }
        if used == 0 && out.len() == written && room {
            bail!("Discord's gateway sent a compressed stream that stopped");
        }
    }
}

/// Whether a gateway address keeps the token it's sent private: TLS, or a
/// test server on this machine.
pub(super) fn secure(url: &str) -> bool {
    let Ok(url) = url::Url::parse(url) else {
        return false;
    };
    match url.scheme() {
        "wss" => true,
        "ws" => match url.host() {
            Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
            Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
            Some(url::Host::Domain(domain)) => domain == "localhost",
            None => false,
        },
        _ => false,
    }
}
