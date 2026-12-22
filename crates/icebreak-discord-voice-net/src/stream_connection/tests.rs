use super::*;

#[test]
fn h265_failure_falls_back_to_h264_even_when_av1_was_offered() {
    let size = (320, 180);
    let shared = Shared::new(size, 0.07);
    let (frames, _) = mpsc::channel(1);
    let (sounds, _) = mpsc::channel(1);
    let sender = StreamSender {
        frames,
        initial: (size, 30),
        sounds,
        shared,
    };
    *lock(&sender.shared.offers) = vec![Codec::Av1, Codec::H265, Codec::H264];
    *lock(&sender.shared.chosen) = Some(Codec::H265);

    sender.withdraw(Codec::H265);

    assert_eq!(lock(&sender.shared.offers).as_slice(), &[Codec::H264]);
    assert_eq!(sender.codec(), None);
    *lock(&sender.shared.chosen) = Some(Codec::H264);
    assert_eq!(sender.codec(), Some(Codec::H264));
}

#[cfg(windows)]
#[test]
fn windows_send_buffer_exhaustion_is_a_packet_drop() {
    let mut sent = Sent::default();
    assert!(
        !sent
            .record_send(Err(std::io::Error::from_raw_os_error(10055)))
            .unwrap()
    );
    assert!(sent.record_send(Ok(1200)).unwrap());
    assert_eq!(sent.send_buffer_drops, 1);
    let error = sent
        .record_send(Err(std::io::Error::from_raw_os_error(10051)))
        .unwrap_err();
    assert_eq!(error.raw_os_error(), Some(10051));
}

#[test]
fn stream_start_recovers_the_first_keyframe_after_a_stray_packet() {
    let now = std::time::Instant::now();
    let packet = |sequence, marker, payload: &[u8]| rtp::Held {
        payload_type: rtp::H265,
        marker,
        sequence,
        timestamp: 3000,
        ssrc: 7,
        payload: payload.to_vec(),
        orientation: None,
    };
    for first in [20_000u16, u16::MAX] {
        let mut video = Video::new(Codec::H265);
        let mut feed = |packet| {
            video.insert(packet, Codec::H265, false, now);
            let (ready, skipped) = video.reorder.ready(now);
            assert_eq!(skipped, 0);
            assert!(video.reorder.to_ask(now).is_empty());
            ready
                .into_iter()
                .find_map(|held| video.push(&held.packet()).frame)
        };
        // A stray first packet puts real media thousands of packets behind.
        assert!(feed(packet(30_000, false, &[2, 1, 0])).is_none());
        // Keep both fragments of the first real keyframe, even across wrap.
        let start = |seq| packet(seq, false, &[98, 1, 0x80 | 19, 7]);
        let end = |seq| packet(seq, true, &[98, 1, 0x40 | 19, 8]);
        assert!(feed(start(first)).is_none());
        let frame = feed(end(first.wrapping_add(1))).unwrap();
        assert_eq!(frame.data, [0, 0, 0, 1, 38, 1, 7, 8]);
        // A late pair cannot rewind a stream already playing.
        assert!(feed(start(first - 100)).is_none());
        assert!(feed(end(first - 99)).is_none());
        assert_eq!(video.reorder.counts(), Some((u32::from(first) + 1, 0)));
    }
}

#[test]
fn stream_start_ignores_padding_and_unsolicited_retransmissions() {
    let now = std::time::Instant::now();
    let mut video = Video::new(Codec::Av1);
    let mut packet = rtp::Held {
        payload_type: rtp::AV1,
        marker: false,
        sequence: 30_000,
        timestamp: 0,
        ssrc: 7,
        payload: vec![],
        orientation: None,
    };
    video.insert(packet.clone(), Codec::Av1, false, now);
    packet.payload.push(1);
    video.insert(packet.clone(), Codec::Av1, true, now);
    assert_eq!(video.reorder.counts(), None);
    for sequence in [10, 12] {
        packet.sequence = sequence;
        video.insert(packet.clone(), Codec::Av1, false, now);
    }
    assert_eq!(video.reorder.to_ask(now), [11]);
    packet.sequence = 11;
    assert_eq!(
        video.insert(packet, Codec::Av1, true, now),
        rtp::Arrival::Recovered
    );
    assert_eq!(video.reorder.ready(now).0.len(), 3);
}

#[test]
fn mobile_stream_orientation_changes_and_returns_upright() {
    let mut video = Video::new(Codec::H264);
    let mut packetizer = Packetizer::new(7, Codec::H264);
    let mut data = vec![0, 0, 0, 1, 0x65];
    data.resize(3000, 1); // Several RTP packets per frame.
    for (timestamp, update, expected) in [
        (0, Some(1), 1),
        (3000, None, 1),
        (6000, Some(3), 3),
        (9000, Some(0), 0),
        (12000, None, 0),
    ] {
        let packets = packetizer.packets(&data, timestamp, true);
        assert!(packets.len() > 1);
        for (index, bytes) in packets.iter().enumerate() {
            let mut packet = rtp::parse(bytes).unwrap();
            if index == packets.len() - 1 {
                packet.orientation = update.map(Orientation::from_cvo);
            }
            let pushed = video.push(&packet);
            if index == packets.len() - 1 {
                assert!(pushed.frame.is_some());
                assert_eq!(video.orientation.turns, expected);
            } else {
                assert!(pushed.frame.is_none());
            }
        }
    }
    assert_eq!(Video::new(Codec::H264).orientation, Orientation::default());
}

#[test]
fn the_encoder_gets_what_resends_leave() {
    assert_eq!(encoder_rate(4_000_000, 0, Some(4_000_000)), 4_000_000);
    assert_eq!(
        encoder_rate(4_000_000, 1_000_000, Some(4_000_000)),
        3_000_000
    );
    assert_eq!(
        encoder_rate(4_000_000, 3_000_000, Some(4_000_000)),
        2_000_000,
        "half at most"
    );
    assert_eq!(encoder_rate(4_000_000, 1_000_000, None), 4_000_000);
}

#[test]
fn paces_frames_by_the_target() {
    // A 40 kB frame at 4 Mbit/s goes out at 10 Mbit/s, in 32 ms.
    assert_eq!(pacing_rate(4_000_000, 250, 40_000, 30), 10_000_000);
    // A 200 kB keyframe goes out within two frames, 67 ms at 30 fps,
    // not 160 ms at 2.5 times the target.
    assert_eq!(pacing_rate(4_000_000, 250, 200_000, 30), 24_000_000);
    assert_eq!(pacing_rate(4_000_000, 250, 200_000, 60), 48_000_000);
    // After a repaired loss, at half that far past the target, but a frame
    // still goes out within two.
    assert_eq!(pacing_rate(4_000_000, 125, 10_000, 30), 5_000_000);
    assert_eq!(pacing_rate(4_000_000, 125, 200_000, 30), 24_000_000);
    // At the cap, a frame of average size at 60 fps.
    assert_eq!(pacing_rate(35_000_000, 250, 73_000, 60), 87_500_000);
    // A 4K keyframe isn't hurried past 100 Mbit/s, where two frames' time
    // would take 360.
    assert_eq!(pacing_rate(20_000_000, 250, 1_500_000, 60), 100_000_000);
}

#[test]
fn a_backed_up_sender_says_so_and_asks_for_no_keyframe() {
    let (frames, mut queued) = mpsc::channel(4);
    let (sounds, _) = mpsc::channel(1);
    let sender = StreamSender {
        frames,
        initial: ((320, 180), 30),
        sounds,
        shared: Shared::new((320, 180), 0.07),
    };
    let frame = |timestamp| Frame {
        data: vec![0, 0, 0, 1, 0x41].into(),
        codec: Codec::H264,
        timestamp,
        keyframe: false,
    };
    assert!(sender.take_keyframe_request(), "a stream starts with one");
    for index in 0..4 {
        assert!(!sender.backed_up(), "{index} frames fit");
        sender.send(frame(index));
    }
    assert!(sender.backed_up());
    assert!(
        !sender.take_keyframe_request(),
        "a picture skipped for the queue leaves nothing missing"
    );
    assert!(queued.try_recv().is_ok());
    assert!(!sender.backed_up(), "and room came back");
    sender.send(frame(4));
    // A frame encoded and then dropped leaves those after it broken.
    sender.send(frame(5));
    assert!(sender.take_keyframe_request());
}

#[test]
fn schedules_a_frame_past_its_burst() {
    let started = Instant::now();
    // Ten packets of 1000 bytes at 8 Mbit/s: a millisecond each past
    // the first eight, which go at once.
    let due: Vec<_> = schedule(started, vec![vec![0; 1000]; 10], 8_000_000)
        .map(|(due, _)| due - started)
        .collect();
    assert_eq!(due[..BURST], [Duration::ZERO; BURST]);
    assert_eq!(
        due[BURST..],
        [Duration::from_millis(8), Duration::from_millis(9)]
    );
}

#[test]
fn learns_the_streamers_video() {
    let mut streamer = Streamer::default();
    streamer.learn(
        12,
        &json!({"user_id": "2", "audio_ssrc": 10, "video_ssrc": 11, "rtx_ssrc": 12}),
    );
    streamer.learn(14, &json!({"video_codec": "H264"}));
    let packet = |ssrc: u32, payload_type: u8| rtp::Packet {
        payload_type,
        marker: false,
        sequence: 0,
        timestamp: 0,
        ssrc,
        payload: &[],
        orientation: None,
    };
    assert_eq!(
        streamer.codec(&packet(11, rtp::VP8)),
        Some(Codec::Vp8),
        "by payload type"
    );
    assert_eq!(
        streamer.codec(&packet(11, 96)),
        Some(Codec::H264),
        "by Discord's choice"
    );
    assert_eq!(
        streamer.codec(&packet(12, rtp::VP8)),
        None,
        "retransmissions aren't frames"
    );
    assert_eq!(streamer.codec(&packet(30, 96)), None);
}

#[test]
fn routes_hevc_retransmissions_from_the_matching_stream() {
    let mut streamer = Streamer::default();
    streamer.learn(
        12,
        &json!({
            "video_ssrc": 626714,
            "streams": [
                {"ssrc": 626712, "rtx_ssrc": 626716},
                {"ssrc": 626714, "rtx_ssrc": 626715}
            ]
        }),
    );
    let packet = rtp::Packet {
        payload_type: rtp::H265_RTX,
        marker: true,
        sequence: 90,
        timestamp: 3000,
        ssrc: 626715,
        payload: &[0, 42, 0x26, 1, 9],
        orientation: None,
    };
    assert_eq!(streamer.rtx, Some(packet.ssrc));
    let repaired = rtp::Held::unwrap_rtx(&packet, streamer.video.unwrap()).unwrap();
    assert_eq!(repaired.ssrc, 626714);
    assert_eq!(repaired.sequence, 42);
    assert_eq!(streamer.codec(&repaired.packet()), Some(Codec::H265));

    streamer.learn(12, &json!({"video_ssrc": 626714}));
    assert_eq!(streamer.rtx, Some(626715));
    streamer.learn(12, &json!({"video_ssrc": 626720}));
    assert_eq!(streamer.rtx, None);
}

#[test]
fn answers_one_request_for_a_keyframe_a_half_second() {
    // Viewers who lost the same packet ask together, and a rate cut loses
    // what it sends, so requests come in runs. One keyframe a half second
    // answers them, the first at once: a run of keyframes at a cut's rate
    // would be lost in its turn, which asks for another.
    let start = std::time::Instant::now();
    let mut answered = None;
    let mut made = vec![];
    for at in [0u64, 1, 499, 500, 900, 1000, 1499, 1500] {
        let now = start + Duration::from_millis(at);
        if keyframe_due(answered, now) {
            answered = Some(now);
            made.push(at);
        }
    }
    assert_eq!(
        made,
        [0, 500, 1000, 1500],
        "one a half second, the first at once"
    );
    // A request a half second after the one before it is answered, so a
    // stream keeps up with a viewer asking as often as it may.
    let asked = start + Duration::from_millis(2000);
    assert!(keyframe_due(Some(asked), asked + KEYFRAME_REQUESTS));
    assert!(!keyframe_due(
        Some(asked),
        asked + KEYFRAME_REQUESTS - Duration::from_millis(1)
    ));
}
