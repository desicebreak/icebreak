use std::net::SocketAddr;
use std::sync::Arc;

use str0m::bwe::Bitrate;
use str0m::media::{Direction, MediaKind, MediaTime};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Input, Output, RtcConfig};

use super::*;

/// A backlogged layer drops its frames, asks for one keyframe once it has
/// caught up, and then lets the keyframe go however long it takes.
#[test]
fn a_backlogged_layer_drops_then_asks_for_one_keyframe() {
    let mut backlog = Backlog::default();
    let layer = (Mid::from("1"), None);
    let other = (Mid::from("2"), None);
    let start = Instant::now();
    let at = |ms: u64| start + Duration::from_millis(ms);
    let waited = |ms: u64| Some(Duration::from_millis(ms));

    assert_eq!(backlog.next(layer, None, at(0)), Verdict::Write);
    assert_eq!(backlog.next(layer, waited(250), at(10)), Verdict::Write);
    assert_eq!(backlog.next(layer, waited(251), at(20)), Verdict::Drop);
    assert_eq!(backlog.next(layer, waited(400), at(40)), Verdict::Drop);
    // Another layer of the call isn't held back by it.
    assert_eq!(backlog.next(other, waited(10), at(40)), Verdict::Write);
    assert_eq!(
        backlog.next(layer, waited(100), at(60)),
        Verdict::DropAndAskKeyframe
    );
    // The keyframe is still draining: what follows it goes, so that the
    // picture it starts isn't broken again.
    assert_eq!(backlog.next(layer, waited(600), at(700)), Verdict::Write);
    // Past the grace, a link that still can't carry it drops again.
    assert_eq!(backlog.next(layer, waited(600), at(1100)), Verdict::Drop);
}

/// One end of a connection between two peers that hand each other their
/// packets directly.
fn peer(address: &str, bitrate: Option<Bitrate>, now: Instant) -> (Rtc, SocketAddr) {
    let config = RtcConfig::new()
        .set_crypto_provider(Arc::new(str0m::crypto::from_feature_flags()))
        .clear_codecs()
        .enable_h264(true);
    let config = match bitrate {
        Some(bitrate) => config.enable_bwe(Some(bitrate)),
        None => config,
    };
    let mut rtc = config.build(now);
    let address: SocketAddr = address.parse().unwrap();
    rtc.add_local_candidate(Candidate::host(address, "udp").unwrap());
    (rtc, address)
}

/// Runs `from` until it waits for time, handing `to` what it sends.
fn pump(from: &mut Rtc, to: &mut Rtc, now: Instant) {
    loop {
        match from.poll_output().unwrap() {
            Output::Timeout(_) => return,
            Output::Transmit(packet) => {
                let receive = Receive {
                    proto: Protocol::Udp,
                    source: packet.source,
                    destination: packet.destination,
                    contents: (&*packet.contents).try_into().unwrap(),
                };
                to.handle_input(Input::Receive(now, receive)).unwrap();
            }
            Output::Event(_) => {}
        }
    }
}

fn step(a: &mut Rtc, b: &mut Rtc, now: &mut Instant) {
    *now += Duration::from_millis(5);
    a.handle_input(Input::Timeout(*now)).unwrap();
    pump(a, b, *now);
    b.handle_input(Input::Timeout(*now)).unwrap();
    pump(b, a, *now);
    pump(a, b, *now);
}

/// What str0m reports of its queue is what the rule needs: frames written
/// faster than the pacer sends them wait ever longer, and the wait ends
/// once no more are written.
#[test]
fn the_pacer_reports_how_long_a_layer_waits() {
    let mut now = Instant::now();
    let (mut publisher, _) = peer("10.0.0.1:1000", Some(Bitrate::kbps(200)), now);
    let (mut server, _) = peer("10.0.0.2:2000", None, now);
    let mut change = publisher.sdp_api();
    let mid = change.add_media(MediaKind::Video, Direction::SendOnly, None, None, None);
    let (offer, pending) = change.apply().unwrap();
    let answer = server.sdp_api().accept_offer(offer).unwrap();
    publisher.sdp_api().accept_answer(pending, answer).unwrap();
    for _ in 0..2000 {
        if publisher.is_connected() && server.is_connected() {
            break;
        }
        step(&mut publisher, &mut server, &mut now);
    }
    assert!(publisher.is_connected(), "the two never connected");
    assert_eq!(queued(&mut publisher, mid, None, now), None);

    // Two seconds of pictures written at once, far past what 200 kbit/s
    // carries. One IDR slice, so that it packetizes as H264.
    let mut picture = vec![0, 0, 0, 1, 0x65];
    picture.resize(20_000, 0x55);
    for frame in 0..60u64 {
        let writer = publisher.writer(mid).unwrap();
        let payload = writer.payload_params().next().unwrap().pt();
        let time = MediaTime::from_90khz(frame * 3000);
        writer.write(payload, now, time, picture.clone()).unwrap();
        step(&mut publisher, &mut server, &mut now);
    }
    let mut backlog = Backlog::default();
    let waited = queued(&mut publisher, mid, None, now);
    assert!(waited > Some(MAX_QUEUED), "waited only {waited:?}");
    assert_eq!(backlog.next((mid, None), waited, now), Verdict::Drop);

    // With nothing more written, it drains, and a keyframe is asked for.
    let drained = (0..24_000).any(|_| {
        step(&mut publisher, &mut server, &mut now);
        let waited = queued(&mut publisher, mid, None, now);
        backlog.next((mid, None), waited, now) == Verdict::DropAndAskKeyframe
    });
    assert!(drained, "the queue never drained");
}
