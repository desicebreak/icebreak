use super::*;

pub(super) async fn send(
    server: &StreamServer,
    user: u64,
    channel: u64,
    mut fps: u32,
    shared: &Shared,
    mut frames: mpsc::Receiver<(Frame, (u32, u32), u32)>,
    mut sounds: mpsc::Receiver<Sound>,
) -> Result<()> {
    let identity = identity(server, user, channel);
    // Keep the exact offer sent in Select Protocol to validate Discord's reply.
    let offered = lock(&shared.offers).clone();
    let mut connection = open(server, user, channel, send_codecs(&offered, &[])).await?;
    let mut size = *lock(&shared.size);
    let cap = |(width, height): (u32, u32), fps| {
        u64::from(max_bitrate(width, height, fps, shared.bits_per_pixel))
    };
    let mut pacing = Controller::new(cap(size, fps));
    #[cfg(test)]
    pacing.start_at(shared.start_at.load(Ordering::Relaxed));
    shared.target.store(pacing.target(), Ordering::Relaxed);
    let mut withdrawn = &offered[..0];
    let mut codec_deadline = None;
    // Recoveries close together; see `call_connection::RETRIES`.
    let mut attempts = 0;
    // Each connection: the first, and another when the stream's server
    // dropped one and couldn't resume it.
    loop {
        let (ssrc, video, rtx) = (connection.ssrc, connection.video, connection.rtx);
        send_json(
            &mut connection.ws,
            12,
            video_attributes(ssrc, video, rtx, size, fps, cap(size, fps)),
        )
        .await?;
        send_json(
            &mut connection.ws,
            5,
            json!({"speaking": SOUNDSHARE, "delay": 0, "ssrc": ssrc}),
        )
        .await?;
        // Discord's choice, or the first offered while it hasn't said.
        let offers = &offered[withdrawn.len()..];
        let chosen = connection.codec.unwrap_or(offers[0]);
        if !offers.contains(&chosen) {
            bail!("Discord asked for {chosen:?} video, and Icebreak offered {offers:?}");
        }
        *lock(&shared.chosen) = Some(chosen);
        *lock(&shared.link) = Link::Connected;
        // A new connection's viewers start from a keyframe.
        shared.keyframe.store(true, Ordering::Relaxed);
        tracing::info!(codec = ?chosen, ?offers, "Discord chose the stream's codec");
        // When the last video sender reports went out, by the time in them.
        let mut echoed = [(0u32, std::time::Instant::now()); ECHOED];
        let mut reports_sent = 0usize;
        let mut packetizer = Packetizer::new(video, chosen);
        let mut history = rtp::History::default();
        // The packets viewers asked for again, waiting their turn on the wire.
        let mut again = rtp::Resends::default();
        // Resends at most at the target's rate, as libwebrtc's limiter keeps them.
        let mut resend_limit = rtp::ResendLimit::default();
        // When a keyframe was last made for a viewer, which is how often one may
        // be made; see `keyframe_due`.
        let mut answered: Option<std::time::Instant> = None;
        let mut heartbeat = beats(connection.interval);
        let mut datagram = vec![0u8; 1500];
        // For RTCP sender reports: packets and payload bytes sent so far.
        let (mut packets, mut octets) = (0u32, 0u32);
        let mut reported = Instant::now() - SENDER_REPORTS;
        // For the log: whether frames went out encrypted and had anyone to be
        // encrypted for, and what came back.
        let mut encrypted = None;
        let mut sent = Sent::default();
        let mut log = tokio::time::interval_at(Instant::now() + LOG_EVERY, LOG_EVERY);
        // The sound's RTP numbering and sender report counts, on the audio SSRC.
        let mut sound_sequence: u16 = rand::random();
        let (mut sound_packets, mut sound_octets) = (0u32, 0u32);
        let mut sound_reported = Instant::now() - SENDER_REPORTS;
        let mut sound_packet = Vec::with_capacity(256);
        // The packets of the frame going out, each with when it's due, and its
        // RTP timestamp. They go out from their own branch, so receiver reports
        // are timed as they come, and the next frame waits until they're out.
        let mut pending: VecDeque<(Instant, Vec<u8>)> = VecDeque::new();
        let mut pending_timestamp = 0u32;
        // Each websocket of this connection: the first, and each one resumed.
        let dropped = loop {
            let up = std::time::Instant::now();
            let ended: Result<()> = async {
                loop {
                    tokio::select! {
                        frame = frames.recv(), if pending.is_empty() => {
                            let Some((frame, wanted, wanted_fps)) = frame else {
                                let _ = connection.ws.close(None).await;
                                return Ok(());
                            };
                            if (wanted, wanted_fps) != (size, fps) {
                                size = wanted;
                                fps = wanted_fps;
                                send_json(&mut connection.ws, 12, video_attributes(ssrc, video, rtx, size, fps, cap(size, fps))).await?;
                                if let Some(reason) = pacing.set_cap(cap(size, fps), std::time::Instant::now()) {
                                    retarget(&pacing, reason, None);
                                }
                            }
                            let now = std::time::Instant::now();
                            shared.target.store(
                                encoder_rate(pacing.target(), resend_limit.rate(now), pacing.sending(now)),
                                Ordering::Relaxed,
                            );
                            let encrypting = connection.dave.encrypting();
                            let alone = connection.dave.alone();
                            if encrypted != Some((encrypting, alone)) {
                                encrypted = Some((encrypting, alone));
                                tracing::info!(
                                    end_to_end = encrypting,
                                    watched = !alone,
                                    dave = connection.dave.status(),
                                    "sending stream frames"
                                );
                            }
                            // Frames encoded before the encoder followed Discord's choice.
                            if Some(frame.codec) != *lock(&shared.chosen) || withdrawn.contains(&frame.codec) {
                                continue;
                            }
                            packetizer.set_codec(frame.codec);
                            let Some(payload) = connection.dave.encrypt(frame.codec, &frame.data) else {
                                continue;
                            };
                            sent.frames += 1;
                            sent.keyframes += u32::from(frame.keyframe);
                            let packets_of_frame = packetizer.packets(&payload, frame.timestamp, frame.keyframe);
                            let bytes: usize = packets_of_frame.iter().map(Vec::len).sum();
                            let rate = pacing_rate(pacing.target(), pacing.burst(now), bytes, fps);
                            pending.extend(schedule(Instant::now(), packets_of_frame, rate));
                            pending_timestamp = frame.timestamp;
                        }
                        _ = tokio::time::sleep_until(pending.front().map_or_else(Instant::now, |&(due, _)| due)), if !pending.is_empty() => {
                            let now = Instant::now();
                            // One clock read for the batch: a packet's age is a coarse
                            // thing beside the window the history keeps it for.
                            let sent_at = std::time::Instant::now();
                            while pending.front().is_some_and(|&(due, _)| due <= now)
                                && let Some((_, mut packet)) = pending.pop_front()
                            {
                                history.remember(&packet, sent_at);
                                let clear = rtp::rtp_clear_len(&packet).unwrap_or(packet.len());
                                let payload_len = packet.len() - clear;
                                connection.transport.seal(&mut packet, clear)?;
                                if !sent.send(&connection.udp, &packet).await? {
                                    continue;
                                }
                                packets = packets.wrapping_add(1);
                                octets = octets.wrapping_add(payload_len as u32);
                                shared.video_bytes.fetch_add(packet.len() as u64, Ordering::Relaxed);
                                shared.video_packets.fetch_add(1, Ordering::Relaxed);
                                pacing.sent(sent_at, packet.len());
                            }
                            if pending.is_empty() && reported.elapsed() >= SENDER_REPORTS {
                                reported = Instant::now();
                                let mut report = rtp::sender_report(
                                    video,
                                    std::time::SystemTime::now(),
                                    pending_timestamp,
                                    packets,
                                    octets,
                                );
                                let middle = rtp::sender_reports(&report).first().map(|&(_, middle)| middle);
                                connection.transport.seal(&mut report, rtp::RTCP_CLEAR)?;
                                if sent.send(&connection.udp, &report).await?
                                    && let Some(middle) = middle
                                {
                                    echoed[reports_sent % ECHOED] = (middle, std::time::Instant::now());
                                    reports_sent += 1;
                                }
                            }
                        }
                        _ = heartbeat.tick() => connection.heartbeat().await?,
                        _ = tokio::time::sleep_until(codec_deadline.unwrap_or_else(Instant::now)), if codec_deadline.is_some() => {
                            bail!("Discord did not select a replacement video codec after the encoder failed");
                        }
                        _ = shared.offers_changed.notified() => {
                            // Withdrawal only removes a prefix of the original offer.
                            let remaining = lock(&shared.offers).len();
                            let (next, offers) = offered.split_at(offered.len() - remaining);
                            if next.len() != withdrawn.len() {
                                withdrawn = next;
                                let waiting = lock(&shared.chosen).is_some_and(|codec| withdrawn.contains(&codec));
                                if waiting {
                                    pending.clear();
                                    codec_deadline = Some(Instant::now() + CODEC_SWITCH_TIMEOUT);
                                }
                                tracing::info!(?offers, ?withdrawn, "offering fewer codecs");
                                let update = send_json(&mut connection.ws, 14, json!({"codecs": send_codecs(offers, withdrawn)}));
                                if let Some(deadline) = codec_deadline {
                                    tokio::time::timeout_at(deadline, update).await.context("Timed out sending the replacement video codecs to Discord")??;
                                } else {
                                    update.await?;
                                }
                            }
                        }
                        message = receive(&mut connection.ws, &mut connection.seq) => {
                            // Not heartbeat acks, nor the keys in the ready message and
                            // session description.
                            if let Some((op, data)) = connection.handle(message?).await?
                                && !matches!(op, 2 | 4 | 6)
                            {
                                let mut text = data.to_string();
                                text.truncate(400);
                                tracing::debug!(op, data = %text, "the stream server said");
                                // Session update: a viewer can't decode the codec, or the
                                // one who couldn't left.
                                if op == 14
                                    && let Some(codec) = data["video_codec"].as_str().and_then(Codec::from_name)
                                {
                                    if lock(&shared.offers).contains(&codec) {
                                        codec_deadline = None;
                                        tracing::info!(?codec, "Discord switched the stream's codec");
                                        let mut chosen = lock(&shared.chosen);
                                        if *chosen != Some(codec) {
                                            pending.clear();
                                        }
                                        shared.keyframe.store(true, Ordering::Relaxed);
                                        *chosen = Some(codec);
                                    } else {
                                        tracing::warn!(?codec, "Discord asked for a codec Icebreak didn't offer");
                                    }
                                }
                                // Tell whoever connected about the video again, in case
                                // the server doesn't pass it on to late viewers.
                                if op == 11 {
                                    send_json(&mut connection.ws, 12, video_attributes(ssrc, video, rtx, size, fps, cap(size, fps))).await?;
                                    send_json(&mut connection.ws, 5, json!({"speaking": SOUNDSHARE, "delay": 0, "ssrc": ssrc})).await?;
                                }
                            }
                        }
                        Some(sound) = sounds.recv() => {
                            let Some(payload) = connection.dave.encrypt_opus(&sound.opus) else {
                                continue;
                            };
                            rtp::write_audio_into(
                                &mut sound_packet,
                                ssrc,
                                sound_sequence,
                                sound.timestamp,
                                sound_packets == 0,
                                &payload,
                            );
                            sound_sequence = sound_sequence.wrapping_add(1);
                            let clear = rtp::rtp_clear_len(&sound_packet).unwrap_or(sound_packet.len());
                            connection.transport.seal(&mut sound_packet, clear)?;
                            if !sent.send(&connection.udp, &sound_packet).await? {
                                continue;
                            }
                            sound_packets = sound_packets.wrapping_add(1);
                            sound_octets = sound_octets.wrapping_add(payload.len() as u32);
                            sent.sounds += 1;
                            if sound_reported.elapsed() >= SENDER_REPORTS {
                                sound_reported = Instant::now();
                                let mut report = rtp::sender_report(
                                    ssrc,
                                    std::time::SystemTime::now(),
                                    sound.timestamp,
                                    sound_packets,
                                    sound_octets,
                                );
                                connection.transport.seal(&mut report, rtp::RTCP_CLEAR)?;
                                sent.send(&connection.udp, &report).await?;
                            }
                        }
                        received = connection.udp.recv(&mut datagram) => {
                            let packet = &mut datagram[..received?];
                            if !rtp::is_rtcp(packet) {
                                sent.rtp_back += 1;
                                continue;
                            }
                            let Some(rtcp) = connection.transport.open(packet, rtp::RTCP_CLEAR) else {
                                sent.unopened += 1;
                                continue;
                            };
                            if tracing::enabled!(tracing::Level::DEBUG) {
                                for (kind, said) in rtp::rtcp_kinds(rtcp) {
                                    *sent.rtcp.entry(kind.clone()).or_default() += 1;
                                    if !said.is_empty() {
                                        sent.said.insert(kind, said);
                                    }
                                }
                            }
                            if rtp::wants_keyframe(rtcp) {
                                sent.requests += 1;
                                shared.keyframe_requests.fetch_add(1, Ordering::Relaxed);
                                let now = std::time::Instant::now();
                                if keyframe_due(answered, now) {
                                    answered = Some(now);
                                    shared.keyframe.store(true, Ordering::Relaxed);
                                }
                            }
                            if let Some(estimate) = rtp::bandwidth_estimate(rtcp, video)
                                && let Some(reason) = pacing.set_estimate(estimate, std::time::Instant::now())
                            {
                                retarget(&pacing, reason, None);
                            }
                            if let Some(reception) = rtp::reception(rtcp, video) {
                                let now = std::time::Instant::now();
                                let trip = echoed
                                    .iter()
                                    .find(|&&(middle, _)| reception.last_report != 0 && middle == reception.last_report)
                                    .and_then(|&(_, sent)| rtp::round_trip(sent, now, reception.delay));
                                if let Some(trip) = trip {
                                    sent.round_trip_ms = Some(trip.as_millis() as u32);
                                }
                                if let Some(reason) = pacing.report(now, trip, &reception) {
                                    retarget(&pacing, reason, Some((trip, reception.fraction_lost)));
                                }
                            }
                            // Answered when their turn comes, a batch a turn: a NACK names
                            // up to 128 packets because a burst left the path's queue
                            // full, and one burst back would fill it again. A request
                            // repeated while its answer is still on its way is the same
                            // lost packet, not another.
                            let now = std::time::Instant::now();
                            let in_flight = pacing.in_flight();
                            let asked = rtp::nacked(rtcp, video);
                            if !asked.is_empty() {
                                // The path dropped these, and no receiver report
                                // counts a packet a resend repairs as lost: the
                                // pacer is the only thing that hears of it.
                                pacing.repaired(now);
                            }
                            for lost in asked.into_iter().take(RESENDS) {
                                if again.ask(lost, now, in_flight) {
                                    sent.asked += 1;
                                } else {
                                    sent.repeats += 1;
                                }
                            }
                        }
                        // The packets viewers asked for again, a batch a turn, between the
                        // loop's other arms like one of its own.
                        _ = tokio::time::sleep_until(again.due(std::time::Instant::now()).into()), if again.waiting() => {
                            let now = std::time::Instant::now();
                            for _ in 0..again.batch(pacing.target(), pacing.burst(now), now) {
                                let Some(lost) = again.next(now) else {
                                    break;
                                };
                                let Some(original) = history.get(lost, now) else {
                                    sent.too_late += 1;
                                    continue;
                                };
                                // Its RTX copy is two bytes longer.
                                if !resend_limit.allows(original.len() + 2, pacing.target(), now) {
                                    again.unsent(lost);
                                    sent.limited += 1;
                                    continue;
                                }
                                let Some(mut packet) = packetizer.retransmit(original, rtx) else {
                                    sent.too_late += 1;
                                    continue;
                                };
                                let clear = rtp::rtp_clear_len(&packet).unwrap_or(packet.len());
                                connection.transport.seal(&mut packet, clear)?;
                                if !sent.send(&connection.udp, &packet).await? {
                                    break;
                                }
                                shared.video_bytes.fetch_add(packet.len() as u64, Ordering::Relaxed);
                                // A resend is the stream's traffic as much as a first
                                // send, so the rate the controller reads includes it.
                                pacing.sent(now, packet.len());
                                shared.resent.fetch_add(1, Ordering::Relaxed);
                                sent.resent += 1;
                            }
                            again.wrote(std::time::Instant::now());
                        }
                        _ = log.tick() => {
                            let target_kbps = pacing.target() / 1000;
                            let sending_kbps = pacing.sending(std::time::Instant::now()).map(|sending| sending / 1000);
                            let received_kbps = pacing.received().map(|received| received / 1000);
                            tracing::debug!(?sent, packets, octets, target_kbps, sending_kbps, received_kbps, "stream sent");
                            sent = Sent::default();
                        }
                    }
                }
            }
            .await;
            let error = match ended {
                Ok(()) => return Ok(()),
                Err(error) => error,
            };
            match resume(&mut connection, &identity, error, up, &mut attempts).await? {
                None => {
                    heartbeat = beats(connection.interval);
                    // Frames went missing while it was away.
                    shared.keyframe.store(true, Ordering::Relaxed);
                }
                Some(dropped) => break dropped,
            }
        };
        let offers = &offered[withdrawn.len()..];
        let codecs = send_codecs(offers, withdrawn);
        connection = reconnect(server, user, channel, codecs, &mut attempts, dropped).await?;
        // The new connection's Discord chooses from the codecs offered now.
        codec_deadline = None;
    }
}

/// Logs why the controller's target changed, with what the receiver report
/// that changed it said: the round trip it measured, and the packets lost out
/// of 256. The encoder gets it, less what resends take, with the next frame.
pub(super) fn retarget(
    pacing: &Controller,
    reason: congestion::Reason,
    report: Option<(Option<Duration>, u8)>,
) {
    tracing::debug!(
        kbps = pacing.target() / 1000,
        %reason,
        round_trip_ms = report.and_then(|(trip, _)| trip).map(|trip| trip.as_millis() as u64),
        lowest_ms = pacing.baseline().map(|trip| trip.as_millis() as u64),
        lost = report.map(|(_, lost)| lost),
        "changing the stream's bitrate"
    );
}

/// What a streamer sent and heard back since it last logged.
#[derive(Debug, Default)]
pub(super) struct Sent {
    pub(super) send_buffer_drops: u32,
    pub(super) frames: u32,
    pub(super) keyframes: u32,
    /// Opus frames of the stream's sound.
    pub(super) sounds: u32,
    /// RTCP by packet type and feedback format, as `type/format`.
    pub(super) rtcp: std::collections::BTreeMap<String, u32>,
    /// What the last of each kind said.
    pub(super) said: std::collections::BTreeMap<String, String>,
    /// Keyframe requests among them.
    pub(super) requests: u32,
    /// Packets viewers asked for again, and the requests among them that
    /// named a packet whose copy was still on its way.
    pub(super) asked: u32,
    pub(super) repeats: u32,
    /// Packets resent when a viewer reported them lost, and those already
    /// gone from the history or too old to be worth sending.
    pub(super) resent: u32,
    pub(super) too_late: u32,
    /// Resends not made because they'd have passed the target's rate.
    pub(super) limited: u32,
    /// RTCP that wouldn't decrypt.
    pub(super) unopened: u32,
    /// RTP, which a streamer isn't sent.
    pub(super) rtp_back: u32,
    /// The last round trip a receiver report measured.
    pub(super) round_trip_ms: Option<u32>,
}

impl Sent {
    pub(super) async fn send(
        &mut self,
        udp: &tokio::net::UdpSocket,
        packet: &[u8],
    ) -> std::io::Result<bool> {
        self.record_send(udp.send(packet).await)
    }

    pub(super) fn record_send(&mut self, result: std::io::Result<usize>) -> std::io::Result<bool> {
        let sent = icebreak_discord_proto::net::udp_packet_sent(result)?;
        if !sent {
            self.send_buffer_drops += 1;
        }
        Ok(sent)
    }
}

/// What the server said about the streamer's video.
#[derive(Default)]
pub(super) struct Streamer {
    pub(super) video: Option<u32>,
    pub(super) rtx: Option<u32>,
    pub(super) codec: Option<Codec>,
}
