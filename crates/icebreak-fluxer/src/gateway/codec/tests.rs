use super::*;

#[test]
fn every_documented_opcode_has_its_number() {
    for opcode in [
        Opcode::Dispatch,
        Opcode::Heartbeat,
        Opcode::Identify,
        Opcode::PresenceUpdate,
        Opcode::VoiceStateUpdate,
        Opcode::VoiceServerPing,
        Opcode::Resume,
        Opcode::Reconnect,
        Opcode::RequestGuildMembers,
        Opcode::InvalidSession,
        Opcode::Hello,
        Opcode::HeartbeatAck,
        Opcode::GatewayError,
        Opcode::VoiceSignal,
        Opcode::LazyRequest,
        Opcode::RequestGuildCounts,
        Opcode::RequestChannelMemberCounts,
        Opcode::ForumUnread,
    ] {
        assert_eq!(Opcode::from_number(opcode.number()), Some(opcode));
    }
    assert_eq!(Opcode::from_number(200), None);
    assert_eq!(Opcode::VoiceServerPing.number(), 5);
}

#[test]
fn an_envelope_is_read_and_written() {
    let bytes = br#"{"op":0,"d":{"content":"hi"},"s":7,"t":"MESSAGE_CREATE"}"#;
    let envelope = Envelope::parse(bytes).expect("a frame");
    assert_eq!(envelope.op, 0);
    assert_eq!(envelope.opcode(), Some(Opcode::Dispatch));
    assert_eq!(envelope.sequence(), Some(7));
    assert_eq!(envelope.t.as_deref(), Some("MESSAGE_CREATE"));
    assert_eq!(envelope.d.as_ref().unwrap()["content"], "hi");

    let again = Envelope::parse(&envelope.to_bytes().unwrap()).expect("read back");
    assert_eq!(again, envelope);
}

#[test]
fn a_frame_may_be_bare_and_may_carry_what_the_build_does_not_know() {
    let hello = Envelope::parse(br#"{"op":10,"d":{"heartbeat_interval":41250}}"#).unwrap();
    assert_eq!(hello.opcode(), Some(Opcode::Hello));
    assert_eq!(hello.s, None);
    assert_eq!(
        hello.to_bytes().unwrap(),
        br#"{"op":10,"d":{"heartbeat_interval":41250}}"#
    );

    let unknown = Envelope::parse(br#"{"op":99,"d":{"anything":true}}"#).expect("kept");
    assert_eq!(unknown.opcode(), None);
    assert_eq!(unknown.d.unwrap()["anything"], true);
}

#[test]
fn a_frame_that_is_not_fluxers_is_refused() {
    assert!(Envelope::parse(b"not json").is_err());
    assert!(Envelope::parse(b"").is_err());
    assert!(Envelope::parse(br#"{"d":{}}"#).is_err());
    assert!(Envelope::parse(br#"{"op":"ten"}"#).is_err());
}

#[test]
fn a_plain_connection_reassembles_fragments_and_splits_coalesced_frames() {
    let mut decoder = Plain::new();
    let frame = br#"{"op":11}"#;
    assert_eq!(decoder.push(&frame[..3]).unwrap(), None);
    assert!(decoder.is_partial());
    assert_eq!(
        decoder.push(&frame[3..]).unwrap().as_deref(),
        Some(frame.as_slice())
    );
    assert!(!decoder.is_partial());

    let two = br#"{"op":11}{"op":7}"#;
    assert_eq!(
        decoder.push(two).unwrap().as_deref(),
        Some(b"{\"op\":11}".as_slice())
    );
    assert_eq!(
        decoder.push(b"").unwrap().as_deref(),
        Some(b"{\"op\":7}".as_slice())
    );
    assert_eq!(decoder.push(b"").unwrap(), None);

    // A frame with a brace inside a string is split where it ends, not
    // where the brace is.
    let mut decoder = Plain::new();
    assert_eq!(
        decoder
            .push(br#"{"op":0,"d":{"content":"a } b"}}"#)
            .unwrap()
            .as_deref(),
        Some(br#"{"op":0,"d":{"content":"a } b"}}"#.as_slice())
    );
}

#[test]
fn an_unclosed_frame_stays_partial() {
    let mut decoder = Plain::new();
    let frame = br#"{"op":0,"d":{"a":"b"}}"#;
    let split = 12;
    assert_eq!(decoder.push(&frame[..split]).unwrap(), None);
    assert!(decoder.is_partial());
    assert_eq!(
        decoder.push(&frame[split..]).unwrap().as_deref(),
        Some(frame.as_slice())
    );
    assert!(!decoder.is_partial());
}

#[test]
fn an_uncompressed_connection_sends_frames_whole() {
    let mut encoder = Passthrough;
    assert_eq!(encoder.push(b"abc").unwrap(), b"abc");
}

mod zstd_tests {
    use super::*;

    #[test]
    fn a_zstd_stream_is_decoded_across_fragments_and_coalesced_frames() {
        let mut encoder = ZstdEncoder::new().expect("an encoder");
        let first = encoder
            .push(br#"{"op":10,"d":{"heartbeat_interval":1000}}"#)
            .expect("compressed");
        let second = encoder.push(br#"{"op":11}"#).expect("compressed");
        let mut stream = first;
        stream.extend_from_slice(&second);

        // Delivered whole: both frames come out, in order.
        let mut decoder = Zstd::new(1 << 20).expect("a decoder");
        let frames = decoder.decode(&stream).expect("decoded");
        assert_eq!(frames.len(), 2, "{frames:?}");
        assert_eq!(frames[0], br#"{"op":10,"d":{"heartbeat_interval":1000}}"#);
        assert_eq!(frames[1], br#"{"op":11}"#);
        assert!(!decoder.is_partial());

        // Delivered in pieces: the same frames, once enough has arrived.
        let mut decoder = Zstd::new(1 << 20).expect("a decoder");
        let mut seen = Vec::new();
        for chunk in stream.chunks(7) {
            for frame in decoder.decode(chunk).expect("decoded") {
                seen.push(frame);
            }
        }
        assert_eq!(seen.len(), 2, "{seen:?}");
        assert_eq!(seen[0], br#"{"op":10,"d":{"heartbeat_interval":1000}}"#);
    }

    #[test]
    fn a_frame_larger_than_the_bound_is_refused() {
        let mut encoder = ZstdEncoder::new().expect("an encoder");
        let big = format!(r#"{{"op":0,"d":"{}"}}"#, "a".repeat(4096));
        let frame = encoder.push(big.as_bytes()).expect("compressed");
        let mut decoder = Zstd::new(64).expect("a decoder");
        assert!(decoder.decode(&frame).is_err());
    }

    #[test]
    fn bytes_that_are_not_zstd_are_refused_rather_than_read() {
        let mut decoder = Zstd::new(1 << 20).expect("a decoder");
        assert!(decoder.decode(b"not compressed at all").is_err());
    }
}
