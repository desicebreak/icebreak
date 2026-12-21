use super::*;

#[test]
pub(super) fn an_audio_packet_takes_the_room_the_last_one_left() {
    // A call and a stream write a frame every 20 ms into the same buffer:
    // the room it has is room the allocator isn't asked for again.
    let mut packet = Vec::new();
    write_audio_into(&mut packet, 1, 0, 0, true, b"the first frame");
    let room = packet.capacity();
    write_audio_into(&mut packet, 1, 1, 960, false, b"the next frame");
    assert_eq!(packet.capacity(), room, "the room carries over");
    assert_eq!(packet.len(), HEADER + b"the next frame".len());
    assert_eq!(&packet[HEADER..], b"the next frame", "the frame it holds");
    assert_eq!(packet[1] & 0x7f, OPUS);
    assert_eq!(packet[1] & 0x80, 0, "only the first frame marks a burst");
    assert_eq!(packet, opus_packet(1, 1, 960, false, b"the next frame"));
    // The room past the frame is for sealing it where it lies.
    assert!(packet.capacity() >= packet.len() + TAG + 4);
}

/// What libwebrtc's `rtcp::TransportFeedback` built (livekit's prebuilt
/// libwebrtc, 51ef663) from 20 about 11, its seventh: base 65530 at 1000 ms,
/// then 65531 at 1001.25 ms, 65532 and 65533 lost, 65534 at 1003, 65535 at
/// 1100, 0 and 1 at 1099 (a negative delta), 2 lost, 3 at 1200.
#[test]
pub(super) fn reads_libwebrtcs_transport_feedback() {
    let hex = "afcd0008000000140000000bfffa000a00000f07d41ad200a005070184fffc0001940002";
    let bytes: Vec<u8> = (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
        .collect();
    let ms = |ms: f64| Some((ms * 1000.0) as i64);
    assert_eq!(
        transport_feedback(&bytes),
        [Feedback {
            sender: 20,
            media: 11,
            count: 7,
            packets: vec![
                (65530, ms(1000.0)),
                (65531, ms(1001.25)),
                (65532, None),
                (65533, None),
                (65534, ms(1003.0)),
                (65535, ms(1100.0)),
                (0, ms(1099.0)),
                (1, ms(1099.0)),
                (2, None),
                (3, ms(1200.0)),
            ],
        }]
    );
}

/// Arrival times as a feedback says them, from the first's.
pub(super) fn arrivals_from_first(feedback: &Feedback) -> Vec<(u16, Option<i64>)> {
    let first = feedback.packets.iter().find_map(|&(_, at)| at).unwrap();
    feedback
        .packets
        .iter()
        .map(|&(sequence, at)| (sequence, at.map(|at| at - first)))
        .collect()
}

#[test]
pub(super) fn feeds_back_each_numbered_packet_and_a_late_one_again() {
    let mut arrivals = Arrivals::default();
    let start = Instant::now();
    let at = |micros: u64| start + Duration::from_micros(micros);
    // Across the wrap, 1 missing, then one 297 ms on: a delta past a byte.
    for (sequence, micros) in [
        (65534, 0),
        (65535, 1_000),
        (0, 2_000),
        (2, 3_000),
        (3, 300_000),
    ] {
        arrivals.arrived(sequence, at(micros));
    }
    let sent = arrivals.feedback(20, 11);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].len() % 4, 0, "whole words");
    assert_eq!(
        usize::from(u16::from_be_bytes([sent[0][2], sent[0][3]]) + 1) * 4,
        sent[0].len()
    );
    let read = transport_feedback(&sent[0]);
    assert_eq!((read[0].sender, read[0].media, read[0].count), (20, 11, 0));
    assert_eq!(
        arrivals_from_first(&read[0]),
        [
            (65534, Some(0)),
            (65535, Some(1_000)),
            (0, Some(2_000)),
            (1, None),
            (2, Some(3_000)),
            (3, Some(300_000)),
        ]
    );
    assert!(arrivals.feedback(20, 11).is_empty(), "nothing new");

    // 1 comes after the feedback that called it lost: the next says it came,
    // and the ones after it again.
    arrivals.arrived(1, at(310_000));
    arrivals.arrived(4, at(311_000));
    let read = transport_feedback(&arrivals.feedback(20, 11)[0]);
    assert_eq!(read[0].count, 1);
    assert_eq!(
        arrivals_from_first(&read[0]),
        [
            (1, Some(0)),
            (2, Some(3_000 - 310_000)),
            (3, Some(300_000 - 310_000)),
            (4, Some(1_000)),
        ]
    );
    assert_eq!((arrivals.numbered, arrivals.sent), (7, 2));
}

#[test]
pub(super) fn splits_feedback_on_many_packets_and_skips_a_stretch_all_lost() {
    let mut arrivals = Arrivals::default();
    let start = Instant::now();
    for sequence in 0..1000u16 {
        arrivals.arrived(
            sequence,
            start + Duration::from_micros(u64::from(sequence) * 100),
        );
    }
    // 1200 lost, then one: two stretches of 400 with nothing in them.
    arrivals.arrived(2200, start + Duration::from_millis(150));
    let sent = arrivals.feedback(1, 2);
    let read: Vec<Feedback> = sent
        .iter()
        .flat_map(|packet| transport_feedback(packet))
        .collect();
    assert!(sent.iter().all(|packet| packet.len() <= 1200));
    let counts: Vec<usize> = read.iter().map(|feedback| feedback.packets.len()).collect();
    assert_eq!(counts, [400, 400, 400, 201], "1200 to 1999 go unreported");
    assert_eq!(
        read[3].packets.first().map(|&(sequence, _)| sequence),
        Some(2000)
    );
    assert!(
        read[..2]
            .iter()
            .all(|feedback| feedback.packets.iter().all(|(_, at)| at.is_some()))
    );
    assert_eq!(
        read[2]
            .packets
            .iter()
            .filter(|(_, at)| at.is_some())
            .count(),
        200
    );
}

#[test]
pub(super) fn reads_and_renumbers_the_transport_sequence() {
    let mut packetizer = Packetizer::new(77, Codec::H264);
    let packets = packetizer.packets(&[0, 0, 0, 1, 0x65, 1, 2, 3], 9000, true);
    let mut packet = packets[0].clone();
    assert_eq!(transport_sequence(&packet), Some(1));
    assert_eq!(
        extension_ids(&packet),
        1 << TRANSPORT_SEQUENCE | 1 << CONTENT_TYPE | 1 << RID
    );
    assert!(set_transport_sequence(&mut packet, 0xbeef));
    assert_eq!(transport_sequence(&packet), Some(0xbeef));
    assert_eq!(
        parse(&packet).unwrap().payload,
        parse(&packets[0]).unwrap().payload
    );
    assert_eq!(
        transport_sequence(&opus_packet(1, 2, 3, true, &[1, 2, 3])),
        None
    );
}

#[test]
pub(super) fn holds_resends_to_the_target_over_half_a_second() {
    let mut limit = crate::rtp::ResendLimit::default();
    let start = Instant::now();
    // 1 Mbit/s: 62,500 bytes a half second, 52 packets of 1,200.
    let allowed = (0..60)
        .filter(|_| limit.allows(1_200, 1_000_000, start))
        .count();
    assert_eq!(allowed, 52);
    assert!(!limit.allows(1_200, 1_000_000, start + Duration::from_millis(499)));
    assert!(limit.allows(1_200, 1_000_000, start + Duration::from_millis(500)));
}
