use super::*;

use crate::congestion::PACE;

mod an_audio_packet_takes;
mod describes_receiver;
mod paces_at_the_cap;
mod reads_the_video;
mod reads_vp9;

#[test]
fn reads_report_blocks() {
    let report = receiver_report(1, 77, (1000, 12, 3), (0, 0));
    let both = [report.clone(), receiver_report(1, 78, (40, 0, 0), (0, 0))].concat();
    assert_eq!(report_blocks(&report), [(77, 12, 1000)]);
    assert_eq!(report_blocks(&both), [(77, 12, 1000), (78, 0, 40)]);
    assert!(report_blocks(&picture_loss(1, 77)).is_empty());
}

#[test]
fn reads_what_a_report_says_about_one_ssrc() {
    let report = receiver_report(1, 77, (1000, 12, 30), (0x1234_5678, 6554));
    let both = [receiver_report(1, 78, (40, 0, 0), (0, 0)), report].concat();
    assert_eq!(
        reception(&both, 77),
        Some(Reception {
            reporter: 1,
            ssrc: 77,
            fraction_lost: 30,
            lost: 12,
            highest: 1000,
            jitter: 0,
            last_report: 0x1234_5678,
            delay: 6554,
        })
    );
    assert_eq!(reception(&both, 79), None);
}

#[test]
fn measures_the_round_trip_from_an_echoed_sender_report() {
    use std::time::{Duration, Instant};
    let sent = Instant::now();
    // Held 0.1 s (6554/65536) of the 0.35 s between.
    let received = sent + Duration::from_millis(350);
    let trip = round_trip(sent, received, 6554).unwrap();
    assert!(
        trip.abs_diff(Duration::from_millis(250)) < Duration::from_millis(1),
        "{trip:?}"
    );
    assert_eq!(
        round_trip(sent, received, 0),
        Some(Duration::from_millis(350))
    );
    assert_eq!(
        round_trip(sent, received, 65_536),
        None,
        "held longer than the trip"
    );
    assert_eq!(round_trip(received, sent, 0), None, "from the future");
}

#[test]
fn packetizes_frames_with_vp8_descriptors() {
    let mut packetizer = Packetizer::new(77, Codec::Vp8);
    let frame: Vec<u8> = (0..2500u32).map(|index| index as u8).collect();
    let packets = packetizer.packets(&frame, 9000, false);
    assert_eq!(packets.len(), 3);
    let mut joined = vec![];
    for (index, packet) in packets.iter().enumerate() {
        assert_eq!(packet[0], 0x90, "version 2, with extensions");
        assert_eq!(packet[1] & 0x7f, VP8);
        assert_eq!(packet[1] & 0x80 != 0, index == 2, "marker on the last");
        assert_eq!(&packet[4..8], &9000u32.to_be_bytes());
        assert_eq!(&packet[8..12], &77u32.to_be_bytes());
        assert_eq!(rtp_clear_len(packet), Some(16));
        // Transport sequence, screen content, then the stream id,
        // padded to whole words.
        let transport = (index + 1) as u8;
        assert_eq!(
            &packet[12..28],
            &[
                0xbe, 0xde, 0, 3, 0x51, 0, transport, 0x70, 1, 0xb2, b'1', b'0', b'0', 0, 0, 0
            ]
        );
        let descriptor = &packet[28..32];
        assert_eq!(descriptor[0], if index == 0 { 0x90 } else { 0x80 });
        joined.extend_from_slice(&packet[32..]);
    }
    assert_eq!(joined, frame);
    let sequence = |packet: &Vec<u8>| u16::from_be_bytes([packet[2], packet[3]]);
    assert_eq!(sequence(&packets[1]), sequence(&packets[0]).wrapping_add(1));
    let picture = |packet: &Vec<u8>| u16::from_be_bytes([packet[30], packet[31]]) & 0x7fff;
    let next = packetizer.packets(&[1], 12000, false);
    assert_eq!(picture(&next[0]), (picture(&packets[0]) + 1) & 0x7fff);
}

#[test]
fn seals_and_opens_both_modes() {
    for mode in TransportMode::PREFERRED {
        let mut transport = Transport::new(mode, &[7; 32]).unwrap();
        let mut packet = Packetizer::new(1, Codec::Vp8)
            .packets(b"frame", 0, false)
            .remove(0);
        let plain = packet.clone();
        let clear = rtp_clear_len(&packet).unwrap();
        transport.seal(&mut packet, clear).unwrap();
        assert_eq!(packet.len(), plain.len() + 20);
        assert_eq!(packet[..clear], plain[..clear], "the header stays readable");
        assert_ne!(packet[clear..plain.len()], plain[clear..]);
        // Opening decrypts the packet where it lies: the buffer handed
        // over is the plaintext itself.
        let mut opening = packet.clone();
        assert_eq!(transport.open(&mut opening, clear), Some(&plain[..]));
        let mut tampered = packet.clone();
        tampered[clear] ^= 1;
        assert_eq!(
            transport.open(&mut tampered, clear),
            None,
            "tampering fails"
        );
    }
    assert!(TransportMode::from_wire("xsalsa20_poly1305").is_err());
}

fn packet(sequence: u16, timestamp: u32, marker: bool, payload: &[u8]) -> Vec<u8> {
    let mut packet = vec![0x80, if marker { 0x80 } else { 0 } | H264];
    packet.extend_from_slice(&sequence.to_be_bytes());
    packet.extend_from_slice(&timestamp.to_be_bytes());
    packet.extend_from_slice(&9u32.to_be_bytes());
    packet.extend_from_slice(payload);
    packet
}

#[test]
fn reassembles_what_the_packetizer_cut() {
    let mut packetizer = Packetizer::new(5, Codec::Vp8);
    let mut assembler = Assembler::new(Codec::Vp8);
    let keyframe: Vec<u8> = [0x10]
        .into_iter()
        .chain((0..3000).map(|index| index as u8))
        .collect();
    let delta = vec![0x11; 1500];
    let mut frames = vec![];
    for (index, frame) in [&keyframe, &delta].into_iter().enumerate() {
        for sent in packetizer.packets(frame, index as u32 * 3000, false) {
            let packet = parse(&sent).unwrap();
            assert_eq!((packet.ssrc, packet.payload_type), (5, VP8));
            frames.extend(assembler.push(&packet).frame);
        }
    }
    assert_eq!(frames.len(), 2);
    assert_eq!((frames[0].keyframe, &frames[0].data), (true, &keyframe));
    assert_eq!((frames[1].keyframe, &frames[1].data), (false, &delta));
}

#[test]
fn drops_frames_after_a_loss_until_a_keyframe() {
    let mut packetizer = Packetizer::new(5, Codec::Vp8);
    let mut assembler = Assembler::new(Codec::Vp8);
    let delta = vec![0x11; 2500];
    // A delta first: nothing to decode it against.
    let mut pushed: Vec<Pushed> = packetizer
        .packets(&delta, 0, false)
        .iter()
        .map(|sent| assembler.push(&parse(sent).unwrap()))
        .collect();
    assert!(pushed.iter().all(|pushed| pushed.frame.is_none()));
    let keyframe = vec![0x10; 2500];
    let mut sent = packetizer.packets(&keyframe, 3000, false);
    sent.remove(1);
    pushed = sent
        .iter()
        .map(|sent| assembler.push(&parse(sent).unwrap()))
        .collect();
    assert!(
        pushed.last().unwrap().lost,
        "a missing packet asks for a keyframe"
    );
    let whole = packetizer.packets(&keyframe, 6000, false);
    let last = whole
        .iter()
        .map(|sent| assembler.push(&parse(sent).unwrap()))
        .last()
        .unwrap();
    assert_eq!(last.frame.map(|frame| frame.keyframe), Some(true));
}

#[test]
fn asks_for_a_keyframe_until_one_comes() {
    let mut packetizer = Packetizer::new(5, Codec::Vp8);
    let mut assembler = Assembler::new(Codec::Vp8);
    let delta = vec![0x11; 500];
    let pushed = packetizer
        .packets(&delta, 0, false)
        .iter()
        .map(|sent| assembler.push(&parse(sent).unwrap()))
        .last()
        .unwrap();
    assert!(pushed.lost, "nothing to decode yet");
    // Padding between frames isn't a loss.
    let padding = Packet {
        payload_type: VP8,
        marker: false,
        sequence: packetizer.sequence,
        timestamp: 0,
        ssrc: 5,
        payload: &[],
        orientation: None,
    };
    packetizer.sequence = packetizer.sequence.wrapping_add(1);
    assert_eq!(assembler.push(&padding), Pushed::default());
    let keyframe = vec![0x10; 500];
    let pushed = packetizer
        .packets(&keyframe, 3000, false)
        .iter()
        .map(|sent| assembler.push(&parse(sent).unwrap()))
        .last()
        .unwrap();
    assert_eq!(pushed.frame.map(|frame| frame.data), Some(keyframe));
    assembler.wait_for_keyframe();
    let pushed = packetizer
        .packets(&delta, 6000, false)
        .iter()
        .map(|sent| assembler.push(&parse(sent).unwrap()))
        .last()
        .unwrap();
    assert!(
        pushed.frame.is_none() && pushed.lost,
        "the decoder missed a frame"
    );
}

#[test]
fn puts_packets_back_in_order_and_asks_for_lost_ones() {
    let start = std::time::Instant::now();
    let at = |ms: u64| start + std::time::Duration::from_millis(ms);
    let held = |sequence: u16| Held {
        payload_type: VP8,
        marker: false,
        sequence,
        timestamp: 0,
        ssrc: 5,
        payload: vec![sequence as u8],
        orientation: None,
    };
    let sequences =
        |ready: Vec<Held>| -> Vec<u16> { ready.iter().map(|held| held.sequence).collect() };
    let mut reorder = Reorder::default();
    // Across the wrap: 65534, 65535, then 1 before 0.
    for sequence in [65534, 65535, 1] {
        assert_eq!(reorder.insert(held(sequence), at(0)), Arrival::New);
    }
    assert_eq!(sequences(reorder.ready(at(0)).0), [65534, 65535]);
    assert_eq!(reorder.to_ask(at(0)), [0], "asked for at once");
    assert!(reorder.to_ask(at(10)).is_empty(), "not again so soon");
    assert_eq!(reorder.insert(held(0), at(20)), Arrival::Recovered);
    assert_eq!(sequences(reorder.ready(at(20)).0), [0, 1]);
    assert_eq!(reorder.insert(held(0), at(30)), Arrival::Late);

    // 2 and 3 never come: asked for ten times, 100 ms apart as libwebrtc
    // asks, held a round trip past the last ask, then given up on.
    reorder.insert(held(4), at(100));
    for ask in 0..10 {
        assert_eq!(reorder.to_ask(at(100 + ask * 100)), [2, 3], "ask {ask}");
        assert!(
            reorder.to_ask(at(150 + ask * 100)).is_empty(),
            "not again so soon"
        );
    }
    assert!(reorder.to_ask(at(1100)).is_empty(), "asked ten times");
    assert_eq!(reorder.ready(at(1199)), (vec![], 0));
    let (ready, skipped) = reorder.ready(at(1200));
    assert_eq!((sequences(ready), skipped), (vec![4], 2));
    // 3 was given up on, and comes anyway: it arrived, so the report says
    // the path lost one rather than two.
    assert_eq!(reorder.insert(held(3), at(1210)), Arrival::Recovered);
    assert_eq!(reorder.counts(), Some((65536 + 4, 1)), "one wrap, one lost");
    // And once it has come, another copy of it isn't a second packet.
    assert_eq!(reorder.insert(held(3), at(1220)), Arrival::Late);
    assert_eq!(reorder.counts(), Some((65536 + 4, 1)));
}

#[test]
fn counts_a_packet_that_came_late_as_arrived() {
    // A report says what the path lost, not what arrived out of order: the
    // delivery point went on without 12, so a count read from it called 12
    // lost, and a streamer reads that as its own uplink losing it.
    let now = std::time::Instant::now();
    let later = now + GIVE_UP;
    let held = |sequence: u16| Held {
        payload_type: VP8,
        marker: false,
        sequence,
        timestamp: 0,
        ssrc: 5,
        payload: vec![0],
        orientation: None,
    };
    let mut reorder = Reorder::default();
    for sequence in [10, 11, 13, 14] {
        reorder.insert(held(sequence), now);
    }
    assert_eq!(reorder.ready(now).0.len(), 2, "10 and 11, without 12");
    assert_eq!(reorder.counts(), Some((14, 1)));
    assert_eq!(reorder.ready(later).0.len(), 2, "13 and 14, given up on 12");
    assert_eq!(reorder.counts(), Some((14, 1)), "12 never came");
    assert_eq!(reorder.insert(held(12), later), Arrival::Recovered);
    assert_eq!(reorder.counts(), Some((14, 0)), "and then it did");
    // A second copy of it is not a second packet.
    assert_eq!(reorder.insert(held(12), later), Arrival::Late);
    assert_eq!(reorder.counts(), Some((14, 0)));
}

#[test]
fn remembers_the_arrivals_near_the_highest() {
    let mut arrived = Arrived::default();
    let top = ARRIVED + 1000;
    assert!(arrived.note(top));
    assert!(!arrived.note(top), "a duplicate");
    assert!(arrived.note(top - 1), "out of order, and new");
    assert_eq!(arrived.count, 2);
    // Older than what's remembered: it can't be told from a packet counted
    // when it first came, so it isn't counted again.
    assert!(!arrived.note(top - ARRIVED));
    assert_eq!(arrived.count, 2);
    // A window that moves keeps what it holds, across a word's worth of it.
    let mut arrived = Arrived::default();
    arrived.note(100);
    arrived.note(99);
    arrived.note(170);
    assert!(!arrived.note(100));
    assert!(!arrived.note(99));
    assert!(arrived.note(98));
    assert_eq!(arrived.count, 4);
    // Far ahead, everything before it is out of reach and it counts.
    assert!(arrived.note(170 + ARRIVED * 4));
    assert!(!arrived.note(169));
    assert_eq!(arrived.count, 5);
}

#[test]
fn bounds_what_a_sender_skipping_ahead_runs_up() {
    let at = |ms: u64| std::time::Instant::now() + std::time::Duration::from_millis(ms);
    let held = |sequence: u16| Held {
        payload_type: VP8,
        marker: false,
        sequence,
        timestamp: 0,
        ssrc: 5,
        payload: vec![0],
        orientation: None,
    };
    let mut reorder = Reorder::default();
    let mut sequence = 0u16;
    for _ in 0..2000 {
        reorder.insert(held(sequence), at(0));
        sequence = sequence.wrapping_add(HELD as u16 - 1);
    }
    assert!(reorder.missing.len() <= MAX_MISSING);
    assert!(reorder.to_ask(at(0)).len() <= MAX_ASKED);
}

#[test]
fn drops_a_frame_that_never_ends() {
    let mut packetizer = Packetizer::new(5, Codec::Vp8);
    let mut assembler = Assembler::new(Codec::Vp8);
    let huge = vec![0x10; MAX_FRAME + 4096];
    let last = packetizer
        .packets(&huge, 0, false)
        .iter()
        .map(|sent| assembler.push(&parse(sent).unwrap()))
        .last()
        .unwrap();
    assert_eq!(last.frame, None);
    assert!(assembler.frame.len() <= MAX_FRAME);
    let keyframe = vec![0x10; 2500];
    let last = packetizer
        .packets(&keyframe, 3000, false)
        .iter()
        .map(|sent| assembler.push(&parse(sent).unwrap()))
        .last()
        .unwrap();
    assert_eq!(last.frame.map(|frame| frame.data), Some(keyframe));
}

/// An AV1 element that carries on in every packet, never reaching the
/// frame, is held to the same limit.
#[test]
fn drops_an_av1_element_that_never_ends() {
    let mut assembler = Assembler::new(Codec::Av1);
    let mut payload = vec![0x50, 0x32];
    payload.resize(CHUNK, 7);
    for sequence in 0..(2 * MAX_FRAME / CHUNK) as u16 {
        assembler.push(&Packet {
            payload_type: AV1,
            marker: false,
            sequence,
            timestamp: 3000,
            ssrc: 5,
            payload: &payload,
            orientation: None,
        });
        // W=1, Z and Y: the one element continues the last packet's
        // and carries on in the next.
        payload[..2].copy_from_slice(&[0xd0, 7]);
    }
    assert!(assembler.obu.len() <= MAX_FRAME);
}

/// A packet with header extensions `profile` and `elements`, padded to
/// whole words, around a one-byte payload.
fn extended(profile: u16, elements: &[u8]) -> Vec<u8> {
    let mut packet = vec![0x90, VP8, 0, 1, 0, 0, 0, 9, 0, 0, 0, 5];
    let words = elements.len().div_ceil(4);
    packet.extend_from_slice(&profile.to_be_bytes());
    packet.extend_from_slice(&(words as u16).to_be_bytes());
    packet.extend_from_slice(elements);
    packet.resize(HEADER + 4 + words * 4, 0);
    packet.push(0x42);
    packet
}
