use super::*;

pub(super) async fn receive_stream(
    server: &StreamServer,
    user: u64,
    channel: u64,
    streamer_id: u64,
    shared: &Shared,
    // Where whole video frames and the sound's Opus frames go.
    (frames, sounds): (
        channel::SyncSender<ReceivedFrame>,
        channel::SyncSender<ReceivedSound>,
    ),
    mut stopped: oneshot::Receiver<()>,
) -> Result<()> {
    let identity = identity(server, user, channel);
    let codecs = receive_codecs(&lock(&shared.offers));
    let mut connection = tokio::select! {
        _ = &mut stopped => return Ok(()),
        opened = open(server, user, channel, codecs.clone()) => opened?,
    };
    let mut received = Received::default();
    // Frames handed to the decoder when the log last looked.
    let mut flowing = 0;
    // Recoveries close together; see `call_connection::RETRIES`.
    let mut attempts = 0;
    // Each connection: the first, and another when the stream's server
    // dropped one and couldn't resume it.
    loop {
        let mut streamer = Streamer {
            codec: connection.codec,
            ..Streamer::default()
        };
        for (op, data) in std::mem::take(&mut connection.early) {
            streamer.learn(op, &data);
        }
        // Media sink wants: the server forwards video at the quality a client
        // asks for, here everything at full quality.
        send_json(&mut connection.ws, 15, json!({"any": 100})).await?;
        *lock(&shared.link) = Link::Connected;

        let mut incoming: HashMap<u32, Video> = HashMap::new();
        let mut asked = Instant::now() - KEYFRAME_REQUESTS;
        let mut heartbeat = beats(connection.interval);
        let mut keyframes = tokio::time::interval(KEYFRAME_REQUESTS);
        // Gives up on missing packets and asks for them again even while
        // nothing arrives.
        let mut repairs = tokio::time::interval(Duration::from_millis(20));
        let mut reports = tokio::time::interval(Duration::from_secs(1));
        // Transport-wide feedback: when each numbered packet arrived, sent every
        // 100 ms as libwebrtc's receivers send it, about the SSRC of the last
        // numbered packet, as theirs name it.
        let mut arrivals = rtp::Arrivals::default();
        let mut numbered_ssrc = None;
        let mut feedbacks = tokio::time::interval(rtp::FEEDBACK_EVERY);
        // The video's last sender report, as its NTP time's middle and when
        // it came, which receiver reports echo for the round trip.
        let mut last_report: Option<(u32, std::time::Instant)> = None;
        let mut datagram = vec![0u8; 2048];
        let mut log = tokio::time::interval_at(Instant::now() + LOG_EVERY, LOG_EVERY);
        // Each websocket of this connection: the first, and each one resumed.
        let dropped = loop {
            let up = std::time::Instant::now();
            let ended: Result<()> = async {
                loop {
                    let mut lost = false;
                    let mut loop_now: Option<std::time::Instant> = None;
                    tokio::select! {
                        _ = &mut stopped => {
                            let _ = connection.ws.close(None).await;
                            return Ok(());
                        }
                        _ = heartbeat.tick() => connection.heartbeat().await?,
                        message = receive(&mut connection.ws, &mut connection.seq) => {
                            if let Some((op, data)) = connection.handle(message?).await? {
                                if !matches!(op, 2 | 4 | 6) {
                                    let mut text = data.to_string();
                                    text.truncate(400);
                                    tracing::debug!(op, data = %text, "the stream server said");
                                }
                                streamer.learn(op, &data);
                            }
                        }
                        _ = keyframes.tick() => {}
                        _ = repairs.tick() => {}
                        _ = feedbacks.tick() => {
                            let Some(media) = numbered_ssrc else { continue };
                            if !transport_feedback(shared) {
                                continue;
                            }
                            for mut feedback in arrivals.feedback(connection.ssrc, media) {
                                connection.transport.seal(&mut feedback, rtp::RTCP_CLEAR)?;
                                connection.udp.send(&feedback).await?;
                                received.feedback += 1;
                            }
                        }
                        _ = reports.tick() => {
                            *lock(&shared.received) = received.so_far();
                            let Some(media) = streamer.video else { continue };
                            let Some(video) = incoming.get_mut(&media) else { continue };
                            let Some((highest, lost)) = video.reorder.counts() else { continue };
                            let (expected, missed) = (
                                highest.wrapping_sub(video.reported.0),
                                lost.saturating_sub(video.reported.1),
                            );
                            let fraction = (u64::from(missed) * 256 / u64::from(expected.max(1))).min(255) as u8;
                            video.reported = (highest, lost);
                            let (middle, delay) = last_report.map_or((0, 0), |(middle, heard)| {
                                (middle, (heard.elapsed().as_secs_f64() * 65536.0) as u32)
                            });
                            let mut report = rtp::receiver_report(connection.ssrc, media, (highest, lost, fraction), (middle, delay));
                            connection.transport.seal(&mut report, rtp::RTCP_CLEAR)?;
                            connection.udp.send(&report).await?;
                        }
                        _ = log.tick() => {
                            tracing::debug!(?received, "stream received");
                            if received.decoded == flowing {
                                tracing::info!(
                                    ?received,
                                    dave = connection.dave.status(),
                                    unreadable = connection.dave.unreadable.as_deref(),
                                    streamer_video = ?streamer.video,
                                    streamer_codec = ?streamer.codec,
                                    "no stream frames reached the decoder lately"
                                );
                            } else if flowing == 0 {
                                tracing::info!(frames = received.decoded, "stream frames are reaching the decoder");
                            }
                            flowing = received.decoded;
                        }
                        length = connection.udp.recv(&mut datagram) => {
                            let packet = &mut datagram[..length?];
                            let arrived = std::time::Instant::now();
                            loop_now = Some(arrived);
                            received.packets += 1;
                            if rtp::is_rtcp(packet) {
                                received.rtcp += 1;
                                let rtcp = connection.transport.open(packet, rtp::RTCP_CLEAR).unwrap_or_default();
                                for report in rtp::sender_times(rtcp) {
                                    // The sound's and the video's, to place
                                    // one against the other.
                                    shared.clocks.report(report, arrived);
                                    if Some(report.ssrc) == streamer.video {
                                        last_report = Some(((report.ntp >> 16) as u32, arrived));
                                    }
                                }
                                continue;
                            }
                            let Some(clear) = rtp::rtp_clear_len(packet) else {
                                received.unparsed += 1;
                                continue;
                            };
                            let Some(plain) = connection.transport.open(packet, clear) else {
                                received.unopened += 1;
                                continue;
                            };
                            let Some(parsed) = rtp::parse_full(plain) else {
                                received.unparsed += 1;
                                continue;
                            };
                            // Every numbered packet counts for the path, whatever it carries.
                            received.extensions |= parsed.extensions;
                            if let Some(sequence) = parsed.transport_sequence {
                                arrivals.arrived(sequence, arrived);
                                received.numbered += 1;
                                numbered_ssrc = Some(parsed.packet.ssrc);
                            }
                            let packet = parsed.packet;
                            received.payload_types.insert(packet.payload_type);
                            if received.ssrcs.len() < 64 {
                                received.ssrcs.insert(packet.ssrc);
                            }
                            if packet.payload_type == rtp::OPUS {
                                received.sounds += 1;
                                match connection.dave.decrypt_opus(streamer_id, packet.payload) {
                                    // A full queue drops sound the player can't keep up with.
                                    Some(opus) => drop(sounds.try_send(ReceivedSound {
                                        opus: opus.into_owned(),
                                        sequence: packet.sequence,
                                        timestamp: packet.timestamp,
                                        ssrc: packet.ssrc,
                                        arrived,
                                    })),
                                    None => received.unheard += 1,
                                }
                                continue;
                            }
                            let resent = streamer.rtx.is_some() && Some(packet.ssrc) == streamer.rtx;
                            if !resent {
                                let Some(codec) = streamer.codec(&packet) else {
                                    received.other += 1;
                                    continue;
                                };
                                received.video += 1;
                                received.video_bytes += packet.payload.len() as u64;
                                streamer.video.get_or_insert(packet.ssrc);
                                if incoming.len() >= MAX_SSRCS && !incoming.contains_key(&packet.ssrc) {
                                    received.other += 1;
                                    continue;
                                }
                                let video = incoming.entry(packet.ssrc).or_insert_with(|| Video::new(codec));
                                if !packet.payload.is_empty()
                                    && (video.started || !video.reorder.before_start(packet.sequence))
                                    && let Some(arrival) = video.reorder.try_take_in_order(packet.sequence)
                                {
                                    if matches!(arrival, rtp::Arrival::Recovered) {
                                        received.reordered += 1;
                                    }
                                    if video.assembler.codec() != codec {
                                        video.assembler = rtp::Assembler::new(codec);
                                    }
                                    let pushed = video.push(&packet);
                                    lost |= deliver_pushed(
                                        &mut connection.dave,
                                        streamer_id,
                                        packet.ssrc,
                                        codec,
                                        video,
                                        pushed,
                                        &frames,
                                        &mut received,
                                    );
                                } else {
                                    let held = rtp::Held::new(&packet);
                                    match video.insert(held, codec, false, arrived) {
                                        rtp::Arrival::New => {}
                                        rtp::Arrival::Recovered => received.reordered += 1,
                                        rtp::Arrival::Late => received.late += 1,
                                    }
                                }
                            } else {
                                received.resent += 1;
                                let Some(held) = streamer.video.and_then(|video| rtp::Held::unwrap_rtx(&packet, video)) else {
                                    received.padding += 1;
                                    continue;
                                };
                                let Some(codec) = streamer.codec(&held.packet()) else {
                                    received.other += 1;
                                    continue;
                                };
                                received.video += 1;
                                received.video_bytes += packet.payload.len() as u64;
                                streamer.video.get_or_insert(held.ssrc);
                                // Packets can name any SSRC: past a few, a new one isn't
                                // given buffers of its own.
                                if incoming.len() >= MAX_SSRCS && !incoming.contains_key(&held.ssrc) {
                                    received.other += 1;
                                    continue;
                                }
                                let video = incoming.entry(held.ssrc).or_insert_with(|| Video::new(codec));
                                match video.insert(held, codec, true, arrived) {
                                    rtp::Arrival::New | rtp::Arrival::Recovered => received.recovered += 1,
                                    rtp::Arrival::Late => received.late += 1,
                                }
                            }
                        }
                    }
                    let now = loop_now.unwrap_or_else(std::time::Instant::now);
                    for (&ssrc, video) in &mut incoming {
                        let codec = video.assembler.codec();
                        let (ready, skipped) = video.reorder.ready(now);
                        received.given_up += skipped;
                        for held in ready {
                            let pushed = video.push(&held.packet());
                            lost |= deliver_pushed(
                                &mut connection.dave,
                                streamer_id,
                                ssrc,
                                codec,
                                video,
                                pushed,
                                &frames,
                                &mut received,
                            );
                        }
                        let missing = video.reorder.to_ask(now);
                        if !missing.is_empty() {
                            received.asked += missing.len() as u64;
                            let mut request = rtp::nack(connection.ssrc, ssrc, &missing);
                            connection.transport.seal(&mut request, rtp::RTCP_CLEAR)?;
                            connection.udp.send(&request).await?;
                        }
                    }
                    // Ask for a keyframe after a loss, or when the decoder asked.
                    if (lost || shared.keyframe.load(Ordering::Relaxed))
                        && asked.elapsed() >= KEYFRAME_REQUESTS
                        && let Some(media) = streamer.video
                    {
                        shared.keyframe.store(false, Ordering::Relaxed);
                        asked = Instant::now();
                        received.keyframe_requests += 1;
                        let mut request = rtp::picture_loss(connection.ssrc, media);
                        connection.transport.seal(&mut request, rtp::RTCP_CLEAR)?;
                        connection.udp.send(&request).await?;
                    }
                }
            }
            .await;
            let error = match ended {
                Ok(()) => return Ok(()),
                Err(error) => error,
            };
            let resumed = tokio::select! {
                _ = &mut stopped => return Ok(()),
                resumed = resume(&mut connection, &identity, error, up, &mut attempts) => resumed?,
            };
            match resumed {
                None => {
                    heartbeat = beats(connection.interval);
                    // Ask for a keyframe, as packets went missing while it was away.
                    shared.keyframe.store(true, Ordering::Relaxed);
                }
                Some(dropped) => break dropped,
            }
        };
        connection = tokio::select! {
            _ = &mut stopped => return Ok(()),
            again = reconnect(server, user, channel, codecs.clone(), &mut attempts, dropped) => again?,
        };
        // The new connection's first frame to decode is a keyframe.
        shared.keyframe.store(true, Ordering::Relaxed);
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "shares frame delivery between fast and reorder paths"
)]
fn deliver_pushed(
    dave: &mut crate::dave::Dave,
    streamer_id: u64,
    ssrc: u32,
    codec: rtp::Codec,
    video: &mut Video,
    pushed: rtp::Pushed,
    frames: &channel::SyncSender<ReceivedFrame>,
    received: &mut Received,
) -> bool {
    let mut lost = pushed.lost;
    let Some(frame) = pushed.frame else {
        return lost;
    };
    received.frames += 1;
    let Some(data) = dave.decrypt(streamer_id, frame.data) else {
        received.unreadable += 1;
        return lost;
    };
    received.decoded += 1;
    let frame = ReceivedFrame {
        codec,
        data,
        keyframe: frame.keyframe,
        timestamp: frame.timestamp,
        ssrc,
        orientation: video.orientation,
    };
    if let Err(channel::TrySendError::Full(_)) = frames.try_send(frame) {
        // The decoder is behind; the frames after this one need it, so wait for a keyframe.
        received.behind += 1;
        video.assembler.wait_for_keyframe();
        lost = true;
    }
    lost
}
