use super::*;

/// A sender whose every other packet end-to-end encryption drops, as a
/// user's log showed for hours, plays a frame a tick, not half speed.
#[test]
pub(super) fn dropped_packets_play_as_nothing_rather_than_lost() {
    let mut encoder = Encoder::new(1, Application::Voice, BITRATE).unwrap();
    let mut speaker = Playout::new(2).unwrap();
    for frame in 0..10u16 {
        // Each dropped packet shares the next frame's timestamp.
        speaker.push(frame * 2, at(frame), tone(&mut encoder, usize::from(frame)));
        speaker.skip(frame * 2 + 1, at(frame + 1));
    }
    for tick in 0..10 {
        assert!(speaker.play().is_some(), "tick {tick}");
    }
    // All ten played; only the last skipped packet is left, which the
    // next tick passes over.
    assert_eq!(speaker.queued(), 0, "{:?}", speaker.waiting);
    assert_eq!(speaker.next, Some(19));
}

/// A burst of dropped packets between two frames, as at the start of
/// people's speech in that log, neither pushes frames out of the queue
/// nor plays as half a second concealed.
#[test]
pub(super) fn a_burst_of_dropped_packets_keeps_the_frames_around_it() {
    let mut encoder = Encoder::new(1, Application::Voice, BITRATE).unwrap();
    let mut speaker = Playout::new(2).unwrap();
    // The burst comes within a frame, sharing a timestamp.
    speaker.push(0, at(0), tone(&mut encoder, 0));
    for sequence in 1..=30 {
        speaker.skip(sequence, at(1));
    }
    for (frame, sequence) in (31..34).enumerate() {
        speaker.push(
            sequence,
            at(frame as u16 + 1),
            tone(&mut encoder, frame + 1),
        );
    }
    assert_eq!(speaker.queued(), 4);
    for _ in 0..4 {
        assert!(speaker.play().is_some());
    }
    assert!(speaker.waiting.is_empty(), "{:?}", speaker.waiting);
    // A packet that comes after its sequence number was skipped plays.
    speaker.skip(34, at(4));
    speaker.push(34, at(4), tone(&mut encoder, 5));
    assert_eq!(speaker.queued(), 1);
    // Skipped ones alone don't start a speaker.
    let mut quiet = Playout::new(2).unwrap();
    for sequence in 0..10 {
        quiet.skip(sequence, at(sequence));
    }
    assert!(quiet.play().is_none());
}

/// A sender whose frames all stop decrypting, as when their key for a
/// new epoch hasn't come, stops after 100 ms and stays silent: the
/// dropped packets that pile up while it's stopped don't start it again
/// to conceal frames that never were.
#[test]
pub(super) fn dropped_packets_alone_dont_start_a_stopped_speaker() {
    let mut encoder = Encoder::new(1, Application::Voice, BITRATE).unwrap();
    let mut speaker = Playout::new(2).unwrap();
    for sequence in 0..10u16 {
        speaker.push(
            sequence,
            at(sequence),
            tone(&mut encoder, usize::from(sequence)),
        );
    }
    let mut sounding = 0;
    for tick in 0..400u16 {
        if tick >= 10 {
            speaker.skip(tick, at(tick));
        }
        sounding += usize::from(speaker.play().is_some());
    }
    // Ten frames, then concealed until it's gone.
    assert_eq!(sounding, 10 + usize::from(GONE) - 1);
    assert!(speaker.next.is_none());
    // Speech that decrypts again plays at once.
    for sequence in 400..403u16 {
        speaker.push(
            sequence,
            at(sequence),
            tone(&mut encoder, usize::from(sequence)),
        );
    }
    assert!(speaker.play().is_some());
    assert_eq!(speaker.next, Some(401));
}

/// A sender's 48 frames, one packet a tick, with two more packets that
/// DAVE drops after the 20th: each holding a frame's time of its own if
/// `own_time`, coming on their own ticks, or else sharing the 20th's
/// timestamp and coming with it. Returns the ticks that sounded and the
/// fewest packets that waited to play after a tick once the dropped
/// ones were passed, two ticks after the second came.
pub(super) fn two_dropped(own_time: bool) -> (usize, usize) {
    let mut encoder = Encoder::new(1, Application::Voice, BITRATE).unwrap();
    let mut speaker = Playout::new(2).unwrap();
    // By tick, what comes: (sequence, timestamp, dropped).
    let mut ticks: Vec<Vec<(u16, u32, bool)>> = Vec::new();
    for frame in 0..48u16 {
        let sequence = if frame < 20 { frame } else { frame + 2 };
        let timestamp = if own_time { at(sequence) } else { at(frame) };
        ticks.push(vec![(sequence, timestamp, false)]);
        if frame == 19 {
            let dropped = [(20, at(20), true), (21, at(21), true)];
            if own_time {
                ticks.extend(dropped.map(|packet| vec![packet]));
            } else {
                ticks
                    .last_mut()
                    .unwrap()
                    .extend(dropped.map(|(sequence, _, _)| (sequence, at(19), true)));
            }
        }
    }
    let (mut sounded, mut fewest) = (0, usize::MAX);
    for tick in 0..ticks.len() + 20 {
        for &(sequence, timestamp, dropped) in ticks.get(tick).into_iter().flatten() {
            if dropped {
                speaker.skip(sequence, timestamp);
            } else {
                speaker.push(sequence, timestamp, tone(&mut encoder, tick));
            }
        }
        sounded += usize::from(speaker.play().is_some());
        if (24..ticks.len()).contains(&tick) {
            fewest = fewest.min(speaker.queued());
        }
    }
    (sounded, fewest)
}

/// Dropped packets each a frame later than the last, as from a sender
/// some of whose frames don't decrypt, held 20 ms of their audio:
/// concealed in their place, they keep the sender's timing, and the
/// 40 ms cushion that waits for late packets. Played from the next
/// packet instead, the frames after came 40 ms early, and nothing was
/// left waiting for a late one.
#[test]
pub(super) fn dropped_packets_that_held_time_are_concealed_in_place() {
    let (sounded, fewest) = two_dropped(true);
    assert_eq!(sounded, 50 + usize::from(GONE) - 1);
    assert_eq!(fewest, START - 1);
}

/// Dropped packets that share a timestamp held no time of their own,
/// as in the log #176 fixed: they play as nothing, and the frames
/// around them keep the cushion.
#[test]
pub(super) fn dropped_packets_sharing_a_timestamp_play_as_nothing() {
    let (sounded, fewest) = two_dropped(false);
    assert_eq!(sounded, 48 + usize::from(GONE) - 1);
    assert_eq!(fewest, START - 1);
}

#[test]
pub(super) fn a_long_stall_keeps_only_the_newest() {
    let mut encoder = Encoder::new(1, Application::Voice, BITRATE).unwrap();
    let mut speaker = Playout::new(2).unwrap();
    let packet = tone(&mut encoder, 0);
    for sequence in 0..(MOST as u16 + 10) {
        speaker.push(sequence, at(sequence), packet.clone());
    }
    assert_eq!(speaker.waiting.len(), MOST);
    assert_eq!(
        speaker.waiting.front().map(|(sequence, _, _)| *sequence),
        Some(10)
    );
}
