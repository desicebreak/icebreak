//! What the player tells the stream's clocks is audible.

use icebreak_discord_voice_net::rtp::SenderReport;

use super::*;

/// The SSRC the tests' sound comes on, and a picture's.
const SOUND: u32 = 7;
const PICTURE: u32 = 8;

/// Clocks where the sound's and the picture's both read zero at one instant.
fn reported() -> Arc<StreamClocks> {
    let clocks = Arc::new(StreamClocks::default());
    for ssrc in [SOUND, PICTURE] {
        let report = SenderReport {
            ssrc,
            ntp: 1 << 32,
            rtp: 0,
        };
        clocks.report(report, Instant::now());
    }
    clocks
}

/// The sound audible now, in milliseconds of its clock.
fn audible(clocks: &StreamClocks) -> Option<i64> {
    let skew = clocks.skew(PICTURE, 0, Instant::now())?;
    Some(-skew / 1000)
}

#[test]
fn says_the_end_of_the_turn_is_heard_after_what_is_queued() {
    let mut encoder = music();
    let opus = tones(&mut encoder, 3);
    let mut playout = Playout::new().unwrap();
    let clocks = reported();
    playout.clocks = Some(clocks.clone());
    push_tones(&mut playout, &opus, 0, SOUND, Instant::now());
    assert_eq!(playout.next(Instant::now()), PLAYING);
    playout.tell(|| None);
    assert_eq!(audible(&clocks), None, "no speakers");
    playout.tell(|| Some(Duration::from_millis(100)));
    // The first 20 ms end 100 ms from now.
    let audible = audible(&clocks).unwrap();
    assert!((-81..=-60).contains(&audible), "{audible}");
}

#[test]
fn a_long_packet_is_heard_a_turn_at_a_time() {
    let mut encoder = music();
    let opus = long(&mut encoder, 0);
    let mut playout = Playout::new().unwrap();
    let clocks = reported();
    playout.clocks = Some(clocks.clone());
    let now = Instant::now();
    playout.push(sound(0, 0, SOUND, opus, now), now);
    assert_eq!(playout.next(now + PRIME), PLAYING);
    playout.tell(|| Some(Duration::ZERO));
    let first = audible(&clocks).unwrap();
    assert!((19..=40).contains(&first), "{first}");
}

/// Speakers with nothing queued past the turn they take.
struct Unqueued;

impl Speakers for Unqueued {
    fn write(&mut self, _: &[i16]) {
        std::thread::sleep(TURN);
    }

    fn latency(&self) -> Option<Duration> {
        Some(Duration::ZERO)
    }
}

#[test]
fn a_stream_turned_all_the_way_down_is_not_audible() {
    let mut encoder = music();
    let opus = tones(&mut encoder, 3);
    for (volume, told) in [(1.0, true), (0.0, false)] {
        let clocks = reported();
        let mut playout = Playout::new().unwrap();
        playout.clocks = Some(clocks.clone());
        let (sounds, heard) = mpsc::sync_channel(8);
        for (at, frame) in opus.iter().enumerate() {
            let timestamp = (at * SAMPLES) as u32;
            let frame = frame.clone();
            sounds
                .send(sound(at as u16, timestamp, SOUND, frame, Instant::now()))
                .unwrap();
        }
        drop(sounds);
        turns(
            &heard,
            &mut playout,
            &mut Unqueued,
            &AtomicBool::new(true),
            &Volume::new(volume),
            &AtomicBool::new(false),
        );
        assert_eq!(audible(&clocks).is_some(), told, "at {volume}");
    }
}
