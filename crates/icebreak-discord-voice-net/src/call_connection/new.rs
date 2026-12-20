use super::*;

impl Media {
    pub(super) fn new(
        video: channel::SyncSender<VideoFrame>,
        stats: Arc<CallStats>,
        connected: Arc<Connected>,
    ) -> Result<Self> {
        Ok(Self {
            encoder: opus::Encoder::new(2, opus::Application::Audio, BITRATE)?,
            encoding: (BITRATE, false),
            pcm: vec![0.0; FRAME * 2],
            packet: vec![0; 1500],
            out: Vec::new(),
            sequence: rand::random(),
            timestamp: rand::random(),
            speaking: false,
            silent: 0,
            short: 0,
            speakers: HashMap::new(),
            users: HashMap::new(),
            priority: HashSet::new(),
            dropped: HashMap::new(),
            encrypting: None,
            filming: None,
            camera_stopped: false,
            watching: Receiving::new(video),
            stats,
            reported: Reported::default(),
            diagnostics: Diagnostics::new(),
            connected,
        })
    }

    /// A new connection: speakers, cameras and their SSRCs start over.
    pub(super) fn reset(&mut self) {
        self.connected.reset();
        self.speakers.clear();
        self.users.clear();
        self.priority.clear();
        self.dropped.clear();
        self.encrypting = None;
        self.camera_stopped = false;
        self.speaking = false;
        self.silent = 0;
        self.watching.reset();
        self.reported.reset();
    }

    pub(super) async fn run(
        &mut self,
        connection: &mut Connection,
        listener: &Arc<dyn Listener>,
        sending: &Mutex<Option<Sending>>,
        orders: &mut mpsc::UnboundedReceiver<Order>,
    ) -> Ended {
        for (op, data) in std::mem::take(&mut connection.early) {
            self.learn(op, &data);
            self.watching.learn(op, &data);
        }
        self.connected.set(connection.dave.users());
        // Each heartbeat measures the ping, which Discord's web client
        // measures this often.
        let interval = connection.interval.min(PING_EVERY);
        let mut heartbeat = tokio::time::interval_at(Instant::now() + interval, interval);
        let mut ticks = tokio::time::interval(Duration::from_millis(20));
        // Windows wakes timers on its 15.6 ms clock unless the process asks
        // for a finer one, as Icebreak does during calls, so a 20 ms tick
        // can come at 31 ms. Catching up on the ticks missed keeps 50 frames a
        // second each way; delaying them sent and played two thirds of that.
        ticks.set_missed_tick_behavior(MissedTickBehavior::Burst);
        let mut keepalive = tokio::time::interval(KEEPALIVE);
        let mut datagram = vec![0u8; 2048];
        let result: Result<Ended> = async {
            // A new connection hears about the camera again, and what's
            // wanted of others'.
            let stopped = std::mem::take(&mut self.camera_stopped);
            if let Some(filming) = self.filming.as_mut() {
                filming.announce(connection).await?;
            } else if stopped {
                call_video::Sending::clear(connection).await?;
            }
            self.watching.ask(connection).await?;
            loop {
                tokio::select! {
                    order = orders.recv() => match order {
                        None | Some(Order::Leave) => return Ok(Ended::Left),
                        Some(Order::Move(to, reply)) => return Ok(Ended::Moved(to, reply)),
                        Some(Order::Film(Some(camera))) => {
                            let mut filming = call_video::Sending::new(camera, connection.video);
                            filming.announce(connection).await?;
                            self.filming = Some(filming);
                        }
                        Some(Order::Film(None)) => {
                            if self.filming.take().is_some() {
                                call_video::Sending::clear(connection).await?;
                            }
                        }
                        Some(Order::Want(wants)) => {
                            self.watching.want(wants);
                            self.watching.ask(connection).await?;
                        }
                    },
                    frame = async {
                        match self.filming.as_mut() {
                            Some(filming) => filming.next().await,
                            None => std::future::pending().await,
                        }
                    } => match (frame, self.filming.as_mut()) {
                        (Some(frame), Some(filming)) => filming.send(connection, frame).await?,
                        // The camera closed.
                        _ => {
                            self.filming = None;
                            call_video::Sending::clear(connection).await?;
                        }
                    },
                    due = ticks.tick() => {
                        self.diagnostics.tick(due.elapsed());
                        if due.elapsed() > STALLED {
                            // The ticks a stall skips pass in the timestamp
                            // all the same.
                            let skipped = due.elapsed().as_millis() / 20;
                            self.timestamp = self
                                .timestamp
                                .wrapping_add(skipped as u32 * FRAME as u32);
                            ticks.reset();
                        }
                        self.send(connection, sending).await?;
                        // After a stall the ticks missed come at once, and
                        // the select may run them before the packets that
                        // came meanwhile are read: the speakers would then
                        // conceal audio that's sitting in the socket, and
                        // play it late afterwards.
                        let started = std::time::Instant::now();
                        let mut read = 0;
                        while catches_up(read, started.elapsed()) {
                            match connection.udp.try_recv(&mut datagram) {
                                Ok(length) => self.receive(connection, &mut datagram[..length]).await?,
                                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => break,
                                Err(error) => return Err(error.into()),
                            }
                            read += 1;
                        }
                        self.diagnostics.read(read, started.elapsed());
                        self.hear(listener);
                        self.watching.repair(connection).await?;
                        if self.diagnostics.since.elapsed() >= DIAGNOSE_EVERY {
                            self.diagnostics.log(&mut self.speakers);
                        }
                    }
                    _ = heartbeat.tick() => {
                        connection.heartbeat().await?;
                        self.secure(connection);
                    }
                    _ = keepalive.tick() => {
                        let mut packet = [0u8; 8];
                        packet[..4].copy_from_slice(&connection.ssrc.to_be_bytes());
                        connection.send_call_packet(&packet).await?;
                    }
                    message = receive(&mut connection.ws, &mut connection.seq) => {
                        let handled = connection.handle(message?).await?;
                        // DAVE's messages change the group, and its code,
                        // and say who is connected.
                        self.secure(connection);
                        self.connected.set(connection.dave.users());
                        if let Some((op, data)) = handled {
                            if op == 6 && let Some(round_trip) = Connection::acked(&data) {
                                self.stats.ping(round_trip);
                            }
                            self.learn(op, &data);
                            if self.watching.learn(op, &data) {
                                self.watching.ask(connection).await?;
                            }
                        }
                    }
                    length = connection.udp.recv(&mut datagram) => {
                        self.receive(connection, &mut datagram[..length?]).await?;
                    }
                }
            }
        }
        .await;
        result.unwrap_or_else(Ended::Dropped)
    }

    /// Waits for a leave or move while disconnected. Camera orders apply
    /// when the call connects again.
    pub(super) async fn wait_for_order(
        &mut self,
        video: u32,
        orders: &mut mpsc::UnboundedReceiver<Order>,
    ) -> Ended {
        loop {
            match orders.recv().await {
                None | Some(Order::Leave) => return Ended::Left,
                Some(Order::Move(to, reply)) => return Ended::Moved(to, reply),
                Some(Order::Film(camera)) => {
                    self.camera_stopped |= camera.is_none() && self.filming.is_some();
                    self.filming = camera.map(|camera| call_video::Sending::new(camera, video));
                }
                Some(Order::Want(wants)) => self.watching.want(wants),
            }
        }
    }

    /// Notes whether frames leave end-to-end encrypted, and the group's
    /// privacy code.
    pub(super) fn secure(&self, connection: &Connection) {
        self.stats
            .encryption(connection.dave.encrypting(), connection.dave.privacy_code());
    }

    /// Learns whose audio each SSRC carries from their speaking messages
    /// and their video ones. Someone already talking when Icebreak joins may
    /// send no speaking message again; their video message, sent for
    /// everyone in the call, names their audio too. Someone who left (13)
    /// takes theirs along, so nothing of them plays or shows them speaking,
    /// and no one else plays quieter for them.
    pub(super) fn learn(&mut self, op: u64, data: &Value) {
        let ssrc = match op {
            5 => &data["ssrc"],
            12 => &data["audio_ssrc"],
            13 => {
                if let Some(user) = data["user_id"]
                    .as_str()
                    .and_then(|id| id.parse::<u64>().ok())
                {
                    self.users.retain(|_, whose| *whose != user);
                    self.speakers.retain(|_, speaker| speaker.user != user);
                    self.priority.remove(&user);
                }
                return;
            }
            _ => return,
        };
        let user = data["user_id"].as_str().and_then(|id| id.parse().ok());
        if let (Some(user), Some(ssrc)) = (user, ssrc.as_u64().filter(|&ssrc| ssrc != 0)) {
            self.users.insert(ssrc as u32, user);
        }
        if let (5, Some(user)) = (op, user) {
            // Discord's web client counts a priority speaker only while
            // their flags say they speak by voice too.
            let flags = u64::from(MICROPHONE) | PRIORITY;
            if data["speaking"].as_u64().unwrap_or(0) & flags == flags {
                self.priority.insert(user);
            } else {
                self.priority.remove(&user);
            }
        }
    }

    /// Logs why a speaker's audio is dropped when the reason changes, and
    /// every 10 s while it lasts, since it otherwise vanishes unheard. The
    /// first dropped frame's size and Opus TOC byte tell silence from speech.
    pub(super) fn report_drop(&mut self, ssrc: u32, reason: &str, dave: &Dave, frame: &[u8]) {
        let full = self.dropped.len() >= MAX_DROPPED;
        match self.dropped.get_mut(&ssrc) {
            Some((last, count)) if last == reason => {
                *count += 1;
                if *count % STILL_DROPPING == 0 {
                    tracing::info!(
                        ssrc,
                        reason,
                        dropped = *count,
                        dave = dave.status(),
                        "still dropping a speaker's audio in a call"
                    );
                }
            }
            // Packets can name any SSRC: past this many, a new one isn't
            // kept or logged.
            None if full => {}
            _ => {
                tracing::info!(
                    ssrc,
                    reason,
                    size = frame.len(),
                    toc = frame.first().copied(),
                    dave = dave.status(),
                    "dropping a speaker's audio in a call"
                );
                self.dropped.insert(ssrc, (reason.to_owned(), 1));
            }
        }
    }

    /// Takes up the bit rate chosen in Voice settings, when it changed.
    /// One libopus refuses keeps the last, and says so once, as it isn't
    /// asked again until the setting changes.
    pub(super) fn follow_bitrate(&mut self) {
        let wanted = (crate::voice::bitrate(), crate::voice::constant_bitrate());
        if wanted == self.encoding {
            return;
        }
        let (bitrate, constant) = wanted;
        let set = self
            .encoder
            .set_bitrate(bitrate)
            .and_then(|()| self.encoder.set_constant_bitrate(constant));
        match set {
            Ok(()) => tracing::info!(bitrate, constant, "the call's microphone bitrate changed"),
            Err(error) => tracing::warn!(%error, bitrate, "the call keeps its bitrate"),
        }
        self.encoding = wanted;
    }

    /// Sends 20 ms of the microphone while it plays, then five silent
    /// frames when it stops. Each call is a tick. A tick with less than a
    /// whole frame of the microphone waiting, as when its thread is held
    /// up, sends nothing: others' clients conceal the missing packet, which
    /// sounds smoother than a frame cut short with silence, and what waited
    /// goes in the next one.
    pub(super) async fn send(
        &mut self,
        connection: &mut Connection,
        sending: &Mutex<Option<Sending>>,
    ) -> Result<()> {
        let taken = {
            let sending = lock(sending);
            match sending.as_ref() {
                Some(sending) if sending.playing.load(Ordering::Relaxed) => {
                    let mut buffer = lock(&sending.buffer);
                    let dropped = sending.dropped.swap(0, Ordering::Relaxed);
                    // It waits interleaved; the diagnostics count
                    // samples of each channel, as a frame does.
                    let waiting = buffer.len() / usize::from(crate::voice::CHANNELS);
                    self.diagnostics.microphone(waiting, dropped);
                    Some(take_frame(&mut buffer, &mut self.pcm))
                }
                _ => None,
            }
        };
        if taken == Some(false) {
            self.short += 1;
            if self.short % SHORT_LOGGED == 1 {
                tracing::debug!(
                    ticks = self.short,
                    "the call's microphone had no whole frame to send"
                );
            }
            self.timestamp = self.timestamp.wrapping_add(FRAME as u32);
            return Ok(());
        }
        let playing = taken == Some(true);
        let marker = playing && !self.speaking;
        if marker {
            send_json(
                &mut connection.ws,
                5,
                json!({"speaking": MICROPHONE, "delay": 0, "ssrc": connection.ssrc}),
            )
            .await?;
            self.speaking = true;
        }
        if playing && self.encrypting != Some(connection.dave.encrypting()) {
            self.encrypting = Some(connection.dave.encrypting());
            tracing::info!(
                encrypting = connection.dave.encrypting(),
                dave = connection.dave.status(),
                "the call's microphone is sending"
            );
        }
        if playing {
            self.follow_bitrate();
            let length = self.encoder.encode_float(&self.pcm, &mut self.packet)?;
            let opus = &self.packet[..length];
            if let Some(payload) = connection.dave.encrypt_opus(opus) {
                Self::transmit(
                    &mut self.sequence,
                    self.timestamp,
                    &mut self.out,
                    connection,
                    &payload,
                    marker,
                )
                .await?;
            }
            self.silent = SILENT_FRAMES;
        } else if self.silent > 0 {
            if let Some(payload) = connection.dave.encrypt_opus(&SILENCE) {
                Self::transmit(
                    &mut self.sequence,
                    self.timestamp,
                    &mut self.out,
                    connection,
                    &payload,
                    false,
                )
                .await?;
            }
            self.silent -= 1;
            if self.silent == 0 {
                self.speaking = false;
                send_json(
                    &mut connection.ws,
                    5,
                    json!({"speaking": 0, "delay": 0, "ssrc": connection.ssrc}),
                )
                .await?;
            }
        }
        self.timestamp = self.timestamp.wrapping_add(FRAME as u32);
        Ok(())
    }

    /// Writes `payload` into this account's next audio packet and sends it,
    /// numbered by `sequence`, which goes on to the next packet. The packet is
    /// written into `out`, which the call keeps: a microphone sends 50 frames
    /// a second, and the buffer keeps its room from one to the next.
    pub(super) async fn transmit(
        sequence: &mut u16,
        timestamp: u32,
        out: &mut Vec<u8>,
        connection: &mut Connection,
        payload: &[u8],
        marker: bool,
    ) -> Result<()> {
        rtp::write_audio_into(out, connection.ssrc, *sequence, timestamp, marker, payload);
        *sequence = sequence.wrapping_add(1);
        let clear = rtp::rtp_clear_len(out).unwrap_or(out.len());
        connection.transport.seal(out, clear)?;
        connection.send_call_packet(out).await?;
        Ok(())
    }
}
