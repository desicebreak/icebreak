//! A share at 35 Mbit/s: the pacing of resends, and what both ends keep of
//! the second or so a viewer waits for a lost packet.

use super::describes_receiver::paced;
use super::*;
use crate::stream_connection::MOST_BITRATE;

/// A packet's bytes, about what a full one of the picture takes.
const BYTES: usize = 1_200;

/// The packets a second at the cap.
const A_SECOND: usize = MOST_BITRATE as usize / 8 / BYTES;

#[test]
fn paces_a_long_run_at_two_and_a_half_times_the_cap() {
    let target = u64::from(MOST_BITRATE);
    let sizes = paced(target, BURST + 9_000, STEP, PACE);
    let second: usize = sizes[1..=1000].iter().sum();
    let paid = (target * PACE / 100 / (8 * PACE_PACKET as u64)) as usize;
    assert!(second.abs_diff(paid) <= 1, "{second} for {paid}");
    assert!(sizes.iter().all(|&batch| batch <= MAX_BATCH));
}

#[test]
fn a_coarse_timer_is_bounded_above_the_cap() {
    // Where the 1 ms timer isn't served, a turn of 15.6 ms is bounded, and
    // still writes faster than the cap.
    let turn = Duration::from_micros(15_600);
    let sizes = paced(u64::from(MOST_BITRATE), BURST + 1_000, turn, PACE);
    assert_eq!(sizes[1], MAX_BATCH);
    let rate = (MAX_BATCH * PACE_PACKET * 8) as u64 * 1_000_000 / turn.as_micros() as u64;
    assert!(rate > u64::from(MOST_BITRATE), "{rate}");
}

#[test]
fn keeps_what_a_viewer_still_waits_for_at_the_cap() {
    let mut history = History::default();
    let start = Instant::now();
    let count = A_SECOND * GIVE_UP.as_millis() as usize / 1000;
    let at = |index: usize| start + GIVE_UP * index as u32 / count as u32;
    for index in 0..count {
        history.remember(&packet(index as u16, 9000, false, &[1; BYTES]), at(index));
    }
    assert!(history.get(0, at(count - 1)).is_some());
}

#[test]
fn holds_what_comes_after_a_gap_until_it_gives_up_at_the_cap() {
    let start = Instant::now();
    let count = A_SECOND;
    let mut reorder = Reorder::default();
    let held = |sequence| Held {
        payload_type: H264,
        marker: false,
        sequence,
        timestamp: 9000,
        ssrc: 9,
        payload: vec![1; 8],
        orientation: None,
    };
    reorder.insert(held(0), start);
    assert_eq!(reorder.ready(start).0.len(), 1);
    // Packet 1 is lost, and a second's worth comes after it.
    for sequence in 2..count as u16 {
        reorder.insert(held(sequence), start);
    }
    let (ready, skipped) = reorder.ready(start + Duration::from_secs(1));
    assert_eq!((ready.len(), skipped), (0, 0), "still waiting for it");
    reorder.insert(held(1), start + Duration::from_secs(1));
    let (ready, skipped) = reorder.ready(start + Duration::from_secs(1));
    assert_eq!((ready.len(), skipped), (count - 1, 0));
}
