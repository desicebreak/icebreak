use super::*;

const SOUND: u32 = 7;
const PICTURE: u32 = 8;
/// The streamer's NTP time, in seconds, both clocks are reported at.
const NOON: u64 = 3_900_000_000;

/// A report that `ssrc`'s clock read `rtp` `seconds` after [`NOON`].
fn report(ssrc: u32, seconds: f64, rtp: u32) -> SenderReport {
    SenderReport {
        ssrc,
        ntp: (NOON << 32).wrapping_add((seconds * 4_294_967_296.0) as i64 as u64),
        rtp,
    }
}

/// Clocks reported at `now`, the sound reading `sound` and the picture
/// `picture` at the same instant, and that sound audible at `now`.
fn clocks(now: Instant, sound: u32, picture: u32) -> StreamClocks {
    let clocks = StreamClocks::default();
    clocks.report(report(SOUND, 0.0, sound), now);
    clocks.report(report(PICTURE, 0.0, picture), now);
    clocks.heard(SOUND, sound, now);
    clocks
}

/// The skew of the picture stamped `rtp`, in milliseconds.
fn skew(clocks: &StreamClocks, rtp: u32, now: Instant) -> Option<i64> {
    clocks.skew(PICTURE, rtp, now).map(|skew| skew / 1000)
}

#[test]
fn a_picture_is_measured_against_the_audible_sound() {
    let now = Instant::now();
    let clocks = clocks(now, 48_000, 900_000);
    assert_eq!(skew(&clocks, 900_000, now), Some(0));
    assert_eq!(skew(&clocks, 900_000 + 18_000, now), Some(200));
    assert_eq!(skew(&clocks, 900_000 - 9_000, now), Some(-100));
}

#[test]
fn the_sound_still_queued_is_not_yet_heard() {
    let now = Instant::now();
    let clocks = clocks(now, 0, 0);
    // The last sample written is heard 100 ms from now, so what's audible now
    // is 100 ms before it.
    clocks.heard(SOUND, 48_000, now + Duration::from_millis(100));
    assert_eq!(skew(&clocks, 90_000, now), Some(100));
    // And time carries the audible sound on between the player's turns.
    assert_eq!(
        skew(&clocks, 90_000, now + Duration::from_millis(150)),
        Some(-50)
    );
}

#[test]
fn each_report_places_its_own_clock() {
    let now = Instant::now();
    let clocks = StreamClocks::default();
    // Reported half a second apart, from starts of their own.
    clocks.report(report(SOUND, 0.0, 1_000), now);
    clocks.report(report(PICTURE, 0.5, 5_000_000), now);
    clocks.heard(SOUND, 1_000 + 24_000, now);
    assert_eq!(skew(&clocks, 5_000_000, now), Some(0));
}

#[test]
fn timestamps_wrap() {
    let now = Instant::now();
    // Both clocks a moment from turning over.
    let clocks = clocks(now, u32::MAX - 2_399, u32::MAX - 4_499);
    // 100 ms on, on both, past the wrap.
    clocks.heard(SOUND, 2_400, now);
    assert_eq!(skew(&clocks, 4_500, now), Some(0));
    // A picture from before the report, the sound after it.
    assert_eq!(skew(&clocks, u32::MAX - 4_499, now), Some(-100));
    // And the other way: the report after the wrap, the picture before it.
    clocks.report(report(PICTURE, 0.0, 4_500), now);
    clocks.report(report(SOUND, 0.0, 2_400), now);
    assert_eq!(skew(&clocks, u32::MAX - 4_499, now), Some(-100));
}

#[test]
fn ntp_time_wraps() {
    let now = Instant::now();
    let clocks = StreamClocks::default();
    let before = SenderReport {
        ssrc: SOUND,
        ntp: u64::MAX - (1 << 31) + 1,
        rtp: 0,
    };
    let after = SenderReport {
        ssrc: PICTURE,
        ntp: 1 << 31,
        rtp: 0,
    };
    clocks.report(before, now);
    clocks.report(after, now);
    clocks.heard(SOUND, 48_000, now);
    assert_eq!(skew(&clocks, 0, now), Some(0));
}

#[test]
fn a_missing_report_or_no_sound_is_unknown() {
    let now = Instant::now();
    let clocks = StreamClocks::default();
    assert_eq!(skew(&clocks, 0, now), None, "nothing at all");
    clocks.report(report(PICTURE, 0.0, 0), now);
    assert_eq!(skew(&clocks, 0, now), None, "no sound");
    clocks.heard(SOUND, 0, now);
    assert_eq!(skew(&clocks, 0, now), None, "the sound never reported");
    clocks.report(report(SOUND, 0.0, 0), now);
    assert_eq!(skew(&clocks, 0, now), Some(0));
}

#[test]
fn stale_reports_and_silence_are_unknown() {
    let now = Instant::now();
    let clocks = clocks(now, 0, 0);
    let soon = now + STALE - Duration::from_millis(1);
    clocks.heard(SOUND, 0, soon);
    assert!(clocks.skew(PICTURE, 0, soon).is_some());
    let late = now + STALE;
    clocks.heard(SOUND, 0, late);
    assert_eq!(skew(&clocks, 0, late), None, "both reports are old");
    clocks.report(report(SOUND, 5.0, 240_000), late);
    assert_eq!(skew(&clocks, 0, late), None, "the picture's still is");
    clocks.report(report(PICTURE, 5.0, 450_000), late);
    clocks.heard(SOUND, 240_000, late);
    assert_eq!(skew(&clocks, 450_000, late), Some(0));
    // The player stopped saying what's audible: deafened, or the sender
    // stopped sending sound.
    assert_eq!(
        skew(&clocks, 450_000, late + SILENT + Duration::from_millis(1)),
        None
    );
}

#[test]
fn another_ssrc_is_unknown_until_it_reports() {
    let now = Instant::now();
    let clocks = clocks(now, 0, 0);
    // The picture comes on another SSRC: the old one's report isn't its.
    assert_eq!(clocks.skew(9, 0, now), None);
    clocks.report(report(9, 0.0, 700_000), now);
    assert_eq!(clocks.skew(9, 700_000, now), Some(0));
    // The sound too.
    clocks.heard(10, 0, now);
    assert_eq!(clocks.skew(9, 700_000, now), None);
    clocks.report(report(10, 0.0, 0), now);
    assert_eq!(clocks.skew(9, 700_000, now), Some(0));
}

#[test]
fn new_ssrcs_replace_the_ones_heard_from_longest_ago() {
    let now = Instant::now();
    let clocks = clocks(now, 0, 0);
    let later = now + Duration::from_secs(1);
    clocks.report(report(SOUND, 1.0, 48_000), later);
    for ssrc in 20..23 {
        clocks.report(report(ssrc, 1.0, 0), later);
    }
    clocks.heard(SOUND, 48_000, later);
    assert_eq!(clocks.skew(PICTURE, 0, later), None, "made room");
    assert!(clocks.skew(20, 0, later).is_some());
}

#[test]
fn a_clock_that_began_again_is_unknown() {
    let now = Instant::now();
    let clocks = clocks(now, 0, 0);
    // The same SSRC, timestamps a minute off what its last report said.
    assert_eq!(skew(&clocks, 90_000 * 60, now), None);
    assert_eq!(skew(&clocks, 0u32.wrapping_sub(90_000 * 60), now), None);
}

#[test]
fn pictures_past_the_bound_are_dropped() {
    let now = Instant::now();
    let mut late = LatePictures::default();
    assert!(!late.drops(None, now), "unknown");
    assert!(!late.drops(Some(500_000), now), "ahead");
    assert!(!late.drops(Some(-80_000), now), "at the bound");
    assert!(late.drops(Some(-80_001), now), "past it");
}

#[test]
fn a_stream_that_stays_late_plays_on() {
    let now = Instant::now();
    let mut late = LatePictures::default();
    let behind = Some(-300_000);
    assert!(late.drops(behind, now));
    assert!(late.drops(behind, now + SKIPS_AT_MOST - Duration::from_millis(1)));
    assert!(!late.drops(behind, now + SKIPS_AT_MOST));
    assert!(!late.drops(behind, now + 3 * SKIPS_AT_MOST));
    // One in time, and the next run is skipped again.
    let again = now + 4 * SKIPS_AT_MOST;
    assert!(!late.drops(Some(0), again));
    assert!(late.drops(behind, again));
}
