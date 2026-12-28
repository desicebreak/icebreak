use super::*;

impl Connection {
    /// Sends a packet in an established call, tolerating a full local send queue.
    pub async fn send_call_packet(&self, packet: &[u8]) -> std::io::Result<bool> {
        icebreak_discord_proto::net::udp_packet_sent(self.udp.send(packet).await)
    }

    /// Identifies, offers `codecs`, and agrees encryption. DAVE starts
    /// knowing `known` are in the call.
    pub async fn open(
        identity: &Identity,
        codecs: Value,
        known: &[u64],
        call_media: bool,
    ) -> Result<Self> {
        let url = gateway_url(&identity.endpoint)?;
        tracing::debug!(host = url.host_str(), "Discord assigned a voice server");
        let (mut ws, _) = timeout(HANDSHAKE, websocket::connect(url.as_str()))
            .await
            .context("the voice server didn't answer")?
            .context("couldn't reach the voice server")?;
        send_json(
            &mut ws,
            0,
            json!({
                "server_id": identity.server_id,
                "user_id": identity.user_id,
                "session_id": identity.session_id,
                "token": identity.token,
                "video": true,
                "streams": identity.streams,
                "max_dave_protocol_version": davey::DAVE_PROTOCOL_VERSION,
            }),
        )
        .await?;

        let mut dave_early = vec![];
        let mut early = vec![];
        let mut seq = None;
        let handshake = async {
            let (mut interval, mut ready) = (None, None);
            while interval.is_none() || ready.is_none() {
                match receive(&mut ws, &mut seq).await? {
                    Incoming::Json(8, hello) => interval = hello["heartbeat_interval"].as_f64(),
                    Incoming::Json(2, data) => ready = Some(data),
                    Incoming::Json(op, data) => early.push((op, data)),
                    Incoming::Dave(event) => dave_early.push(event),
                    Incoming::Roster(op, data, event) => {
                        early.push((op, data));
                        dave_early.push(event);
                    }
                }
            }
            let (interval, ready) = (interval.unwrap_or(41_250.0), ready.unwrap_or_default());
            tracing::debug!(%ready, "the voice server is ready");
            let ssrc = ready["ssrc"]
                .as_u64()
                .context("the voice server sent no SSRC")? as u32;
            let ip: IpAddr = ready["ip"]
                .as_str()
                .context("the voice server sent no address")?
                .parse()?;
            let port = ready["port"]
                .as_u64()
                .context("the voice server sent no port")? as u16;
            let modes = ready["modes"].as_array().into_iter().flatten();
            let mode = TransportMode::PREFERRED
                .into_iter()
                .find(|mode| {
                    modes
                        .clone()
                        .any(|offered| offered.as_str() == Some(mode.as_wire()))
                })
                .context("the voice server offers no encryption Icebreak knows")?;
            // Discord numbers the video SSRCs after the audio one.
            let stream = &ready["streams"][0];
            let video = stream["ssrc"]
                .as_u64()
                .map_or(ssrc.wrapping_add(1), |ssrc| ssrc as u32);
            let rtx = stream["rtx_ssrc"]
                .as_u64()
                .map_or(ssrc.wrapping_add(2), |ssrc| ssrc as u32);

            let udp = UdpSocket::bind(if ip.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" }).await?;
            udp.connect((ip, port)).await?;
            primed(&udp).await;
            let (address, port) = discover(&udp, ssrc).await?;
            send_json(
                &mut ws,
                1,
                json!({
                    "protocol": "udp",
                    "codecs": codecs,
                    "data": {"address": address.to_string(), "port": port, "mode": mode.as_wire()},
                }),
            )
            .await?;
            let session = loop {
                match receive(&mut ws, &mut seq).await? {
                    Incoming::Json(4, session) => break session,
                    Incoming::Json(op, data) => early.push((op, data)),
                    Incoming::Dave(event) => dave_early.push(event),
                    Incoming::Roster(op, data, event) => {
                        early.push((op, data));
                        dave_early.push(event);
                    }
                }
            };
            let mut described = session.clone();
            if let Some(fields) = described.as_object_mut() {
                fields.remove("secret_key");
            }
            tracing::debug!(session = %described, "the voice server described the session");
            let key: Vec<u8> = session["secret_key"]
                .as_array()
                .context("the voice server sent no key")?
                .iter()
                .filter_map(|byte| byte.as_u64().map(|byte| byte as u8))
                .collect();
            let mode = session["mode"]
                .as_str()
                .map(TransportMode::from_wire)
                .transpose()?
                .unwrap_or(mode);
            let transport = Transport::new(mode, &key)?;
            let version = session["dave_protocol_version"].as_u64().unwrap_or(0) as u16;
            let codec = session["video_codec"].as_str().and_then(Codec::from_name);
            // What the server tries on this connection, for the log: the
            // experiments ready offered and the bandwidth estimation the
            // session picked, which a path Discord adapts to differently
            // from another's would show.
            let experiments = (
                ready["experiments"].to_string(),
                session["bandwidth_estimation_experiment"].to_string(),
            );
            anyhow::Ok((
                interval,
                ssrc,
                video,
                rtx,
                udp,
                transport,
                version,
                codec,
                experiments,
            ))
        };
        let (interval, ssrc, video, rtx, udp, transport, version, codec, experiments) =
            timeout(HANDSHAKE, handshake)
                .await
                .context("the voice server took too long to connect")??;

        let mut dave = Dave::new(identity.user, identity.group);
        for &user in known {
            dave.recognise(user);
        }
        for (op, data) in &early {
            let mut text = data.to_string();
            text.truncate(400);
            tracing::debug!(op, data = %text, "the voice server said while connecting");
            log_video(*op, data);
            if let Some(user) = announced(*op, data) {
                dave.recognise(user);
            }
        }
        send_out(&mut ws, dave.start(version)).await?;
        for event in dave_early {
            log_clients(&event);
            send_out(&mut ws, dave.handle(event)).await?;
        }
        tracing::info!(
            dave = version,
            ?codec,
            server = %identity.server_id,
            group = identity.group,
            experiments = %experiments.0,
            bandwidth_estimation = %experiments.1,
            "connected to a Discord voice server"
        );
        let priority = if call_media {
            crate::voice_qos::apply(&udp)
        } else {
            None
        };
        Ok(Self {
            ws,
            _priority: priority,
            udp,
            transport,
            dave,
            ssrc,
            video,
            rtx,
            interval: heartbeat(interval),
            codec,
            early,
            seq,
            unanswered: false,
        })
    }

    /// Opens the voice gateway again after it dropped, carrying on the same
    /// session: the UDP socket, its keys and DAVE's group stay as they were.
    pub async fn resume(&mut self, identity: &Identity) -> Result<()> {
        let url = gateway_url(&identity.endpoint)?;
        let resumed = async {
            let (mut ws, _) = websocket::connect(url.as_str()).await?;
            send_json(
                &mut ws,
                7,
                json!({
                    "server_id": identity.server_id,
                    "session_id": identity.session_id,
                    "token": identity.token,
                    "seq_ack": self.seq.map_or(-1, |seq| seq as i64),
                }),
            )
            .await?;
            let mut seq = self.seq;
            loop {
                match receive(&mut ws, &mut seq).await? {
                    Incoming::Json(9, _) => break,
                    Incoming::Json(8, hello) => {
                        if let Some(interval) = hello["heartbeat_interval"].as_f64() {
                            self.interval = heartbeat(interval);
                        }
                    }
                    Incoming::Json(op, data) => self.early.push((op, data)),
                    Incoming::Dave(event) => {
                        log_clients(&event);
                        let out = self.dave.handle(event);
                        send_out(&mut ws, out).await?;
                    }
                    Incoming::Roster(op, data, event) => {
                        log_clients(&event);
                        let out = self.dave.handle(event);
                        send_out(&mut ws, out).await?;
                        self.early.push((op, data));
                    }
                }
            }
            anyhow::Ok((ws, seq))
        };
        let (ws, seq) = timeout(HANDSHAKE, resumed)
            .await
            .context("the voice server took too long to resume")??;
        self.ws = ws;
        self.seq = seq;
        self.unanswered = false;
        tracing::info!(server = %identity.server_id, "resumed the Discord voice connection");
        Ok(())
    }

    /// Sends a heartbeat, or fails when the last one wasn't answered by now:
    /// a voice server gone silent, or the path to it, as Discord's client
    /// takes it, which resumes then.
    pub async fn heartbeat(&mut self) -> Result<()> {
        if self.unanswered {
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "the voice server stopped answering heartbeats",
            )
            .into());
        }
        self.unanswered = true;
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_millis() as u64);
        send_json(
            &mut self.ws,
            3,
            json!({"t": nonce, "seq_ack": self.seq.map_or(-1, |seq| seq as i64)}),
        )
        .await
    }

    /// The round trip a heartbeat ACK (op 6) measures: from the
    /// heartbeat's nonce, the time it left, until now.
    pub fn acked(data: &Value) -> Option<std::time::Duration> {
        let sent = data["t"].as_u64()?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_millis() as u64;
        Some(std::time::Duration::from_millis(now.checked_sub(sent)?))
    }

    /// Answers DAVE; other messages go back to the caller.
    pub async fn handle(&mut self, message: Incoming) -> Result<Option<(u64, Value)>> {
        match message {
            Incoming::Dave(event) => {
                log_clients(&event);
                let out = self.dave.handle(event);
                send_out(&mut self.ws, out).await?;
                Ok(None)
            }
            Incoming::Json(op, data) => {
                if op == 6 {
                    self.unanswered = false;
                }
                log_video(op, &data);
                if let Some(user) = announced(op, &data) {
                    self.dave.recognise(user);
                }
                Ok(Some((op, data)))
            }
            Incoming::Roster(op, data, event) => {
                log_clients(&event);
                let out = self.dave.handle(event);
                send_out(&mut self.ws, out).await?;
                Ok(Some((op, data)))
            }
        }
    }
}

/// Logs who the voice server says connected (op 11) or left (op 13).
pub(super) fn log_clients(event: &Event) {
    match event {
        Event::ClientsConnect(connect) => tracing::debug!(
            target: VOICE_PRESENCE,
            users = ?connect.user_ids,
            "voice server: clients connected (op 11)"
        ),
        Event::ClientDisconnect(disconnect) => tracing::debug!(
            target: VOICE_PRESENCE,
            user = disconnect.user_id.0,
            "voice server: client disconnected (op 13)"
        ),
        _ => {}
    }
}

/// Logs whom a video message (op 12), which comes for everyone in a call,
/// names.
pub(super) fn log_video(op: u64, data: &Value) {
    if op == 12 {
        tracing::debug!(
            target: VOICE_PRESENCE,
            user = data["user_id"].as_str(),
            audio_ssrc = data["audio_ssrc"].as_u64(),
            "voice server: video attributes (op 12)"
        );
    }
}

/// Someone a voice gateway message says is in the call, for DAVE's check of
/// the people proposed into its group: speaking (5) and video attributes
/// (12) carry one; op 11, which lists them, goes to DAVE itself.
pub(super) fn announced(op: u64, data: &Value) -> Option<u64> {
    match op {
        5 | 12 => data["user_id"].as_str()?.parse().ok(),
        _ => None,
    }
}
