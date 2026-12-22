use super::*;

/// A fake stream server with one streamer and one viewer: the servers to
/// give each, and what its path dropped.
///
/// Down, it does what an SFU does with the streamer's packets: opens each,
/// numbers it on its own leg to the viewer (extension 5), seals it again and
/// sends it down the path. Up, it keeps the viewer's transport-wide feedback
/// for its estimate of that leg, and passes the rest of the viewer's RTCP on
/// to the streamer. On a policed path it sends the streamer a REMB of its
/// estimate every 250 ms once it has one. A path that loses packets at random
/// isn't a slow one, and whether Discord's server lowers a stream for random
/// loss, as libwebrtc's older loss-based estimate does, isn't known, so there
/// it estimates and doesn't send.
pub(super) async fn fake_server(
    loss: Loss,
    delay: Duration,
    seed: u64,
) -> (StreamServer, StreamServer, Arc<Mutex<PathCounts>>) {
    let key: [u8; 32] = std::array::from_fn(|index| index as u8 * 7 + 1);
    let sender_udp = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
    let viewer_udp = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
    let sender_ws = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let viewer_ws = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let server = |listener: &TcpListener| StreamServer {
        stream_key: format!("call:5:{STREAMER}"),
        user_id: "1".into(),
        session_id: "session".into(),
        rtc_server_id: "100".into(),
        token: "token".into(),
        endpoint: format!("ws://{}", listener.local_addr().unwrap()),
    };
    let (sending, watching) = (server(&sender_ws), server(&viewer_ws));
    tokio::spawn(gateway(
        sender_ws,
        sender_udp.local_addr().unwrap().port(),
        STREAMER_SSRC,
        key,
        vec![],
    ));
    let video = json!({
        "user_id": STREAMER.to_string(), "audio_ssrc": STREAMER_SSRC,
        "video_ssrc": STREAMER_SSRC + 1, "rtx_ssrc": STREAMER_SSRC + 2,
    });
    tokio::spawn(gateway(
        viewer_ws,
        viewer_udp.local_addr().unwrap().port(),
        VIEWER_SSRC,
        key,
        vec![(12, video)],
    ));

    let counts = Arc::new(Mutex::new(PathCounts::default()));
    let clients: Arc<Mutex<(Option<SocketAddr>, Option<SocketAddr>)>> = Arc::default();
    let downlink = Arc::new(Mutex::new(Downlink::new()));
    let transport = || {
        Arc::new(Mutex::new(
            rtp::Transport::new(rtp::TransportMode::from_wire(MODE).unwrap(), &key).unwrap(),
        ))
    };
    let (to_viewer, to_sender) = (transport(), transport());
    let sender_line = delay_line(sender_udp.clone());
    let estimates = loss.policer.is_some();
    // Down: the streamer's packets to the viewer, sent from the viewer's
    // server socket. Up: the viewer's RTCP to the streamer.
    for (from, to, down, seed) in [
        (sender_udp.clone(), viewer_udp.clone(), true, seed),
        (
            viewer_udp.clone(),
            sender_udp.clone(),
            false,
            seed.rotate_left(17) ^ 0x9e37_79b9,
        ),
    ] {
        let (clients, counts, downlink) = (clients.clone(), counts.clone(), downlink.clone());
        let (to_viewer, to_sender) = (to_viewer.clone(), to_sender.clone());
        let line = if down {
            delay_line(to)
        } else {
            sender_line.clone()
        };
        tokio::spawn(async move {
            let mut path = Path::new(loss, delay, seed);
            let mut datagram = vec![0u8; 2048];
            loop {
                let Ok((length, peer)) = from.recv_from(&mut datagram).await else {
                    return;
                };
                let packet = &mut datagram[..length];
                if let Some(answer) = discovery_answer(packet, peer) {
                    {
                        let mut known = lock(&clients);
                        if down {
                            known.0 = Some(peer);
                        } else {
                            known.1 = Some(peer);
                        }
                    }
                    let _ = from.send_to(&answer, peer).await;
                    continue;
                }
                let target = {
                    let known = lock(&clients);
                    if down { known.1 } else { known.0 }
                };
                let Some(target) = target else { continue };
                let packet = if down {
                    renumber(packet, &to_viewer, &downlink)
                } else {
                    take_feedback(packet, &to_sender, &downlink, &counts)
                };
                let Some(packet) = packet else { continue };
                let dropped = path.drops(packet.len());
                {
                    let mut counts = lock(&counts);
                    let side = if down {
                        &mut counts.down
                    } else {
                        &mut counts.up
                    };
                    *side = (path.sent, path.dropped);
                }
                if !dropped {
                    let _ = line.send((Instant::now() + path.delay, packet, target));
                }
            }
        });
    }
    // The estimate, to the streamer, four times a second once there is one.
    if estimates {
        let counts = counts.clone();
        tokio::spawn(async move {
            let mut every = tokio::time::interval(Duration::from_millis(250));
            loop {
                every.tick().await;
                let estimate = lock(&downlink).estimate;
                let (Some(estimate), Some(sender)) = (estimate, lock(&clients).0) else {
                    continue;
                };
                let mut packet = remb(SERVER_SSRC, estimate, &[STREAMER_SSRC + 1]);
                if lock(&to_sender).seal(&mut packet, rtp::RTCP_CLEAR).is_err() {
                    continue;
                }
                {
                    let mut counts = lock(&counts);
                    counts.estimates += 1;
                    counts.lowest_estimate = Some(
                        counts
                            .lowest_estimate
                            .map_or(estimate, |lowest| lowest.min(estimate)),
                    );
                }
                let _ = sender_line.send((Instant::now(), packet, sender));
            }
        });
    }
    (sending, watching, counts)
}

/// A streamer's packet on its way to the viewer: RTCP as it came, RTP
/// opened, numbered on the server's leg to the viewer, and sealed again.
pub(super) fn renumber(
    packet: &mut [u8],
    transport: &Mutex<rtp::Transport>,
    downlink: &Mutex<Downlink>,
) -> Option<Vec<u8>> {
    if rtp::is_rtcp(packet) {
        return Some(packet.to_vec());
    }
    let length = packet.len();
    let clear = rtp::rtp_clear_len(packet)?;
    let mut plain = lock(transport).open(packet, clear)?.to_vec();
    if rtp::transport_sequence(&plain).is_some() {
        let sequence = lock(downlink).number(length);
        rtp::set_transport_sequence(&mut plain, sequence);
    }
    lock(transport).seal(&mut plain, clear).ok()?;
    Some(plain)
}

/// The viewer's RTCP on its way to the streamer: its transport-wide feedback
/// kept for the server's estimate, the rest passed on.
pub(super) fn take_feedback(
    packet: &mut [u8],
    transport: &Mutex<rtp::Transport>,
    downlink: &Mutex<Downlink>,
    counts: &Mutex<PathCounts>,
) -> Option<Vec<u8>> {
    if !rtp::is_rtcp(packet) {
        return Some(packet.to_vec());
    }
    let rtcp = lock(transport).open(packet, rtp::RTCP_CLEAR)?.to_vec();
    let now = Instant::now();
    let mut rest = vec![];
    let mut left = &rtcp[..];
    while left.len() >= 4 {
        let length = (usize::from(u16::from_be_bytes([left[2], left[3]])) + 1) * 4;
        let one = &left[..length.min(left.len())];
        if one[1] == 205 && one[0] & 0x1f == 15 {
            for feedback in rtp::transport_feedback(one) {
                lock(counts).feedback += 1;
                lock(downlink).feedback(&feedback, now);
            }
        } else {
            rest.extend_from_slice(one);
        }
        left = left.get(length..).unwrap_or_default();
    }
    if rest.len() < rtp::RTCP_CLEAR {
        return None;
    }
    lock(transport).seal(&mut rest, rtp::RTCP_CLEAR).ok()?;
    Some(rest)
}

/// A frame as x264 lays one out, Annex B: an IDR or a slice NAL unit of
/// `length` bytes in all, which names its `index` and has no start code
/// inside.
pub(super) fn make_frame(index: u64, keyframe: bool, length: usize) -> Vec<u8> {
    let mut frame = vec![0, 0, 0, 1, if keyframe { 0x65 } else { 0x41 }];
    frame.extend((0..16).map(|nibble| ((index >> (60 - nibble * 4)) & 0xf) as u8 + 1));
    let fill = (index % 250) as u8 + 1;
    frame.resize(length.max(frame.len()), fill);
    frame
}

pub(super) fn frame_index(data: &[u8]) -> Option<u64> {
    let nibbles = data.get(5..21)?;
    nibbles.iter().try_fold(0u64, |index, &nibble| {
        Some(index << 4 | u64::from(nibble.checked_sub(1)?))
    })
}

/// How a stream went for its viewer.
#[derive(Debug)]
pub(crate) struct Watched {
    /// Frames the sender was handed, and those the viewer got.
    pub sent: u64,
    pub shown: u64,
    /// From the sender's first frame to the viewer's first picture.
    pub first_picture: Option<Duration>,
    /// The longest time no new picture came, once the first had.
    pub longest_freeze: Duration,
    /// Frames that came wrong: not what was sent, or a frame after one the
    /// viewer never got, which a decoder would smear.
    pub broken: u64,
    pub keyframes_sent: u64,
    pub received: ReceivedSoFar,
    pub path: PathCounts,
    /// The streamer's target each second, in kbit/s.
    pub targets: Vec<u64>,
    /// What the streamer sent: video packets and bytes, and resends.
    pub sent_so_far: SentSoFar,
    /// Pictures the streamer didn't encode, its queue being full.
    pub skipped: u64,
}

/// What a run changes from the usual: a share of Balanced quality, which a
/// frame a period is made for.
#[derive(Clone, Copy)]
pub(crate) struct Feed {
    /// Bits a pixel a frame the share may take.
    pub bits_per_pixel: f64,
    /// The bit/s the stream starts at, or 0 for the usual start.
    pub start_at: u64,
    /// Pictures made at once, then none for as many periods, as after a
    /// stall: more than the queue holds are skipped.
    pub at_once: u64,
}

impl Default for Feed {
    fn default() -> Self {
        Self {
            bits_per_pixel: 0.07,
            start_at: 0,
            at_once: 1,
        }
    }
}

/// Streams `seconds` of 1080p at `fps` across a path with `loss` each way
/// and `delay` each way, and reports how it went for the viewer.
pub(crate) fn stream_across(
    loss: Loss,
    delay: Duration,
    fps: u32,
    seconds: u64,
    seed: u64,
    feedback: bool,
) -> Watched {
    stream_fed(loss, delay, fps, seconds, seed, feedback, Feed::default())
}

/// [`stream_across`], with `feed`.
pub(crate) fn stream_fed(
    loss: Loss,
    delay: Duration,
    fps: u32,
    seconds: u64,
    seed: u64,
    feedback: bool,
    feed: Feed,
) -> Watched {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let (sending, watching, counts) = runtime.block_on(fake_server(loss, delay, seed));
    let shared = Shared::new((1920, 1080), feed.bits_per_pixel);
    shared.start_at.store(feed.start_at, Ordering::Relaxed);
    let sender = StreamSender::connect(sending, (1920, 1080), fps, shared).unwrap();
    let receiver = StreamReceiver::start(watching, vec![Codec::H264]).unwrap();
    if !feedback {
        receiver.without_feedback();
    }
    let wait = Instant::now();
    while sender.link() != Link::Connected || receiver.link() != Link::Connected {
        assert!(
            wait.elapsed() < Duration::from_secs(10),
            "the stream didn't connect"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let sent: Arc<Mutex<HashMap<u64, (bool, usize)>>> = Arc::default();
    let started = Instant::now();
    let end = started + Duration::from_secs(seconds);
    let encoder = {
        let sent = sent.clone();
        std::thread::spawn(move || {
            let mut keyframes = 0;
            let mut since_keyframe = u64::MAX;
            let period = Duration::from_secs(1) / fps;
            let mut index = 0u64;
            let mut pictures = 0u64;
            let mut skipped = 0;
            let mut targets = vec![];
            let mut vbv = usize::MAX / 2;
            while Instant::now() < end {
                if pictures.is_multiple_of(u64::from(fps)) {
                    targets.push(sender.target() / 1000);
                }
                pictures += 1;
                let next = started + period * ((pictures / feed.at_once) * feed.at_once) as u32;
                // As the stream worker does: a picture the queue has no room
                // for is not encoded.
                if sender.backed_up() {
                    skipped += 1;
                    std::thread::sleep(next.saturating_duration_since(Instant::now()));
                    continue;
                }
                let keyframe =
                    sender.take_keyframe_request() || since_keyframe >= u64::from(fps) * 3;
                // x264 at the target, a keyframe twelve frames' worth, within
                // the VBV Icebreak gives it (h264.c: the target as the most,
                // half a second's worth as the buffer): a keyframe takes from
                // the buffer and the frames after it pay it back, down to an
                // eighth of a frame.
                let target = sender.target();
                let frame_bytes = (target / 8 / u64::from(fps)) as usize;
                let buffer = (target / 8 / 2) as usize;
                vbv = (vbv + frame_bytes).min(buffer);
                let wanted = if keyframe {
                    frame_bytes * 12
                } else {
                    frame_bytes
                };
                let length = wanted.min(vbv).max(frame_bytes / 8);
                vbv = vbv.saturating_sub(length);
                since_keyframe = if keyframe { 0 } else { since_keyframe + 1 };
                keyframes += u64::from(keyframe);
                lock(&sent).insert(index, (keyframe, length));
                sender.send(Frame {
                    data: make_frame(index, keyframe, length).into(),
                    codec: Codec::H264,
                    timestamp: (index * 90_000 / u64::from(fps)) as u32,
                    keyframe,
                });
                index += 1;
                std::thread::sleep(next.saturating_duration_since(Instant::now()));
            }
            (index, keyframes, sender, targets, skipped)
        })
    };
    let mut shown = 0;
    let mut broken = 0;
    let mut first_picture = None;
    let mut last: Option<(u64, Instant)> = None;
    let mut longest_freeze = Duration::ZERO;
    while Instant::now() < end {
        let Some(frame) = receiver.next(Duration::from_millis(20)) else {
            continue;
        };
        let now = Instant::now();
        let index = frame_index(&frame.data);
        let expected = index.and_then(|index| lock(&sent).get(&index).copied());
        let whole = index
            .zip(expected)
            .is_some_and(|(index, (keyframe, length))| {
                keyframe == frame.keyframe && frame.data == make_frame(index, keyframe, length)
            });
        let follows = frame.keyframe
            || last
                .zip(index)
                .is_some_and(|((before, _), index)| index == before + 1);
        if !whole || !follows {
            broken += 1;
        }
        shown += 1;
        first_picture.get_or_insert(now - started);
        if let Some((_, at)) = last {
            longest_freeze = longest_freeze.max(now - at);
        }
        last = index.map(|index| (index, now));
    }
    if let Some((_, at)) = last {
        longest_freeze = longest_freeze.max(end.saturating_duration_since(at));
    }
    let (sent_frames, keyframes_sent, sender, targets, skipped) = encoder.join().unwrap();
    let sent_so_far = sender.sent();
    let received = receiver.received();
    let path = std::mem::take(&mut *lock(&counts));
    drop(receiver);
    runtime.shutdown_background();
    Watched {
        sent: sent_frames,
        shown,
        first_picture,
        longest_freeze,
        broken,
        keyframes_sent,
        received,
        path,
        targets,
        sent_so_far,
        skipped,
    }
}

pub(super) fn describe(name: &str, watched: &Watched) -> String {
    let loss = |(sent, dropped): (u64, u64)| 100.0 * dropped as f64 / sent.max(1) as f64;
    format!(
        "{name}: shown {}/{} frames ({:.0}%), first picture {:?} ms, longest freeze {} ms, broken {}, \
         skipped {}, keyframes {}, path lost {:.1}% down / {:.1}% up, viewer lost {} repaired {} keyframe requests {} behind {} unreadable {}, \
         feedback {} estimates {} lowest {:?} kbit/s, targets {:?}, sent {} kbit/s in {} packets and {} resent",
        watched.shown,
        watched.sent,
        100.0 * watched.shown as f64 / watched.sent.max(1) as f64,
        watched.first_picture.map(|first| first.as_millis()),
        watched.longest_freeze.as_millis(),
        watched.broken,
        watched.skipped,
        watched.keyframes_sent,
        loss(watched.path.down),
        loss(watched.path.up),
        watched.received.lost,
        watched.received.repaired,
        watched.received.keyframe_requests,
        watched.received.behind,
        watched.received.unreadable,
        watched.path.feedback,
        watched.path.estimates,
        watched.path.lowest_estimate.map(|lowest| lowest / 1000),
        watched.targets,
        watched.sent_so_far.video_bytes * 8 / 1000 / watched.targets.len().max(1) as u64,
        watched.sent_so_far.video_packets,
        watched.sent_so_far.resent,
    )
}
