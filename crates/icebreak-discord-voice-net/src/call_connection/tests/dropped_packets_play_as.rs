use super::*;

/// A sender whose every other packet end-to-end encryption drops, as a
/// user's log showed for hours, plays a frame a tick, not half speed.
#[test]
pub(super) fn dropped_packets_play_as_nothing_rather_than_lost() {
    let mut encoder = opus::Encoder::new(1, opus::Application::Voice, BITRATE).unwrap();
    let mut speaker = Speaker::new(7).unwrap();
    for frame in 0..10u16 {
        // Each dropped packet shares the next frame's timestamp.
        speaker.push(frame * 2, at(frame), tone(&mut encoder, usize::from(frame)));
        speaker.skip(frame * 2 + 1, at(frame + 1));
    }
    for tick in 0..10 {
        assert!(speaker.next().is_some(), "tick {tick}");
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
    let mut encoder = opus::Encoder::new(1, opus::Application::Voice, BITRATE).unwrap();
    let mut speaker = Speaker::new(7).unwrap();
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
        assert!(speaker.next().is_some());
    }
    assert!(speaker.waiting.is_empty(), "{:?}", speaker.waiting);
    // A packet that comes after its sequence number was skipped plays.
    speaker.skip(34, at(4));
    speaker.push(34, at(4), tone(&mut encoder, 5));
    assert_eq!(speaker.queued(), 1);
    // Skipped ones alone don't start a speaker.
    let mut quiet = Speaker::new(8).unwrap();
    for sequence in 0..10 {
        quiet.skip(sequence, at(sequence));
    }
    assert!(quiet.next().is_none());
}

/// A sender whose frames all stop decrypting, as when their key for a
/// new epoch hasn't come, stops after 100 ms and stays silent: the
/// dropped packets that pile up while it's stopped don't start it again
/// to conceal frames that never were.
#[test]
pub(super) fn dropped_packets_alone_dont_start_a_stopped_speaker() {
    let mut encoder = opus::Encoder::new(1, opus::Application::Voice, BITRATE).unwrap();
    let mut speaker = Speaker::new(7).unwrap();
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
        sounding += usize::from(speaker.next().is_some());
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
    assert!(speaker.next().is_some());
    assert_eq!(speaker.next, Some(401));
}

/// What a call's thread does through a 300 ms stall on a machine where
/// reading a packet is slow, `catch_up` deciding how many a tick reads
/// before it plays: someone talking, a camera's video at 300 packets a
/// second, and RTCP. Time is counted, not measured: a datagram of
/// audio takes 100 µs, RTCP 150 and video 300, about fifty times what
/// opening and parsing one takes here (0.6 to 3 µs, and DAVE about as
/// much again for audio), as on a slow processor that a game keeps busy. Between ticks it reads a packet at a time, and a due
/// tick waits for the packet being read, as `select!` does. Returns the
/// longest a tick's microphone waited, once due, for the tick before to
/// finish reading (the stall's missed ticks come at once, so each waits
/// for the last), the audio packets that came too late to play, and the
/// ticks from the stall on that played nothing for the speaker.
pub(super) fn through_a_stall(
    catch_up: impl Fn(usize, Duration) -> bool,
) -> (Duration, usize, usize) {
    #[derive(Clone, Copy)]
    enum Kind {
        Audio(u16),
        Video,
        Rtcp,
    }
    let mut encoder = opus::Encoder::new(1, opus::Application::Voice, BITRATE).unwrap();
    let packet = tone(&mut encoder, 0);
    let mut speaker = Speaker::new(7).unwrap();
    let micros = |micros: u64| Duration::from_micros(micros);
    let (stall, stalled_for, end) = (micros(1_000_000), micros(300_000), micros(3_000_000));
    let mut arrivals: Vec<(Duration, Kind)> = Vec::new();
    for frame in 0..(end.as_micros() / 20_000) as u16 {
        arrivals.push((
            micros(3_000 + u64::from(frame) * 20_000),
            Kind::Audio(frame),
        ));
    }
    for at in (0..end.as_micros() as u64).step_by(3_333) {
        arrivals.push((micros(at + 500), Kind::Video));
    }
    for at in (0..end.as_micros() as u64).step_by(100_000) {
        arrivals.push((micros(at + 7_000), Kind::Rtcp));
    }
    arrivals.sort_by_key(|(at, _)| *at);
    let cost = |kind: Kind| match kind {
        Kind::Audio(_) => micros(100),
        Kind::Video => micros(300),
        Kind::Rtcp => micros(150),
    };
    let mut socket = arrivals.into_iter().peekable();
    let mut read = |now: &mut Duration, speaker: &mut Speaker, late: &mut usize| {
        let (_, kind) = socket.next_if(|(at, _)| *at <= *now)?;
        if let Kind::Audio(sequence) = kind {
            if speaker.next.is_some_and(|next| before(sequence, next)) {
                *late += 1;
            }
            speaker.push(sequence, at(sequence), packet.clone());
        }
        *now += cost(kind);
        Some(())
    };
    let (mut now, mut due, mut sent) = (Duration::ZERO, Duration::ZERO, Duration::ZERO);
    let (mut held, mut late, mut silent) = (Duration::ZERO, 0, 0);
    while due < end {
        if now >= stall && now < stall + stalled_for {
            // Held up by something else, not by reading.
            now = stall + stalled_for;
            sent = now;
        }
        if now < due {
            // Between ticks: one packet, or wait for the next to come.
            if read(&mut now, &mut speaker, &mut late).is_none() {
                now = due.min(now + micros(100));
            }
            continue;
        }
        // A tick: the microphone goes out, the socket is read, and
        // everyone plays.
        held = held.max(now - due.max(sent));
        sent = now;
        let started = now;
        let mut count = 0;
        while catch_up(count, now - started) && read(&mut now, &mut speaker, &mut late).is_some() {
            count += 1;
        }
        let played = speaker.next().is_some();
        if due >= stall && !played {
            silent += 1;
        }
        due += micros(20_000);
    }
    (held, late, silent)
}

#[test]
pub(super) fn reading_after_a_stall_doesnt_hold_up_the_microphone() {
    let (held, late, silent) = through_a_stall(catches_up);
    // Never longer than the budget and a packet.
    assert!(
        held <= CATCH_UP_TIME + Duration::from_micros(300),
        "{held:?}"
    );
    // The speaker's audio was all read in time to play, and played on
    // every tick from the stall on, concealed while it waited.
    assert_eq!((late, silent), (0, 0));
    // Reading up to 64 packets whatever they cost held the ticks up.
    let (held, _, _) = through_a_stall(|read, _| read < CATCH_UP);
    assert!(held > Duration::from_millis(10), "{held:?}");
}

/// A sender's 48 frames, one packet a tick, with two more packets that
/// DAVE drops after the 20th: each holding a frame's time of its own if
/// `own_time`, coming on their own ticks, or else sharing the 20th's
/// timestamp and coming with it. Returns the ticks that sounded and the
/// fewest packets that waited to play after a tick once the dropped
/// ones were passed, two ticks after the second came.
pub(super) fn two_dropped(own_time: bool) -> (usize, usize) {
    let mut encoder = opus::Encoder::new(1, opus::Application::Voice, BITRATE).unwrap();
    let mut speaker = Speaker::new(7).unwrap();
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
        sounded += usize::from(speaker.next().is_some());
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
pub(super) fn diagnostics_count_the_microphone_and_late_ticks() {
    let mut diagnostics = Diagnostics::new();
    for waiting in [FRAME * 2, FRAME / 2, 0, FRAME] {
        diagnostics.microphone(waiting, 10);
    }
    assert_eq!(
        (
            diagnostics.mic_frames,
            diagnostics.mic_underfilled,
            diagnostics.mic_empty
        ),
        (4, 1, 1)
    );
    assert_eq!(
        (diagnostics.mic_fewest, diagnostics.mic_dropped),
        (Some(0), 40)
    );
    // 99 ticks on time and one 40 ms late: 99 in 100 within the first
    // step, and the latest beyond the steps counted.
    for _ in 0..99 {
        diagnostics.tick(Duration::from_micros(100));
    }
    diagnostics.tick(Duration::from_millis(40));
    assert_eq!(diagnostics.late_p99(), Duration::from_micros(LATE_STEP));
    assert_eq!(diagnostics.latest, Duration::from_millis(40));
    diagnostics.tick(Duration::from_millis(40));
    assert_eq!(
        diagnostics.late_p99(),
        Duration::from_micros(LATE_STEP * LATE_STEPS as u64)
    );
    let mut speakers = HashMap::from([(1, Speaker::new(7).unwrap())]);
    speakers.get_mut(&1).unwrap().concealed = 3;
    diagnostics.log(&mut speakers);
    assert_eq!(speakers[&1].concealed, 0);
    assert_eq!(diagnostics.mic_frames, 0);
}

#[test]
pub(super) fn a_long_stall_keeps_only_the_newest() {
    let mut encoder = opus::Encoder::new(1, opus::Application::Voice, BITRATE).unwrap();
    let mut speaker = Speaker::new(7).unwrap();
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
