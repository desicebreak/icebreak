//! Tests of the order frames play in, and what covers a gap.

use super::*;

#[test]
fn sound_that_comes_while_the_player_waits_is_played_and_not_thrown_away() {
    let sent = START + 5;
    let (sending, arriving) = mpsc::sync_channel(sent);
    let mut encoder = music();
    // Every packet arrives during a blocking wait. Three start playback
    // and five more play after them.
    let sender = std::thread::spawn(move || {
        for at in 0..sent {
            std::thread::sleep(Duration::from_millis(15));
            let packet = tone(&mut encoder, at);
            let timestamp = (at * SAMPLES) as u32;
            let sound = sound(at as u16, timestamp, 9, packet, Instant::now());
            if sending.send(sound).is_err() {
                break;
            }
        }
    });
    let mut playout = Playout::new().unwrap();
    let mut output = Recorded::default();
    let hearing = AtomicBool::new(true);
    let volume = Volume::new(1.0);
    let stop = AtomicBool::new(false);
    let started = Instant::now();
    turns(
        &arriving,
        &mut playout,
        &mut output,
        &hearing,
        &volume,
        &stop,
    );
    sender.join().unwrap();
    assert_eq!(
        playout.counts.came, sent as u64,
        "every packet that came was queued"
    );
    assert_eq!(
        playout.counts.played, sent as u64,
        "and every one of them reached the playhead"
    );
    assert_eq!(playout.counts.late, 0, "none came after its slot played");
    assert_eq!(playout.counts.trimmed, 0, "and none waited too long");
    assert_eq!(playout.counts.lost, 0, "nothing was skipped by the sender");
    assert!(
        output.written() >= sent,
        "{} turns reached the speakers",
        output.written()
    );
    let first = *output
        .first
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let first = first.expect("sound played");
    assert!(
        first.saturating_duration_since(started) < Duration::from_millis(400),
        "first sound {:?} in",
        first.saturating_duration_since(started)
    );
}

#[test]
fn plays_frames_in_order_and_drops_what_comes_twice() {
    let mut encoder = music();
    let opus = tones(&mut encoder, 4);
    let mut playout = Playout::new().unwrap();
    let now = Instant::now();
    push_tones(&mut playout, &opus, 0, 7, now);
    assert_eq!(playout.counts.came, 4, "all four came in order");
    assert_eq!(playout.next(now), PLAYING, "three waiting start it");
    // The packet it just played, again: its slot has gone.
    assert_eq!(
        playout.push(sound(0, 0, 7, opus[0].clone(), now), now),
        Landing::Late
    );
    // And one still waiting, again: it can only play once.
    let timestamp = 2 * SAMPLES as u32;
    assert_eq!(
        playout.push(sound(2, timestamp, 7, opus[2].clone(), now), now),
        Landing::Duplicate
    );
    for at in 1..4 {
        assert_eq!(playout.next(now), PLAYING, "frame {at}");
    }
    assert!(playout.waiting.is_empty());
}

#[test]
fn holds_a_gap_for_a_late_packet_then_conceals_it() {
    let mut encoder = music();
    let opus = tones(&mut encoder, 5);
    let mut playout = Playout::new().unwrap();
    let now = Instant::now();
    push_tones(&mut playout, &opus[..2], 0, 7, now);
    // Two are short of the three that start it, so they play because the
    // first waited out PRIME.
    let primed = now + PRIME;
    assert_eq!(playout.next(primed), PLAYING);
    assert_eq!(playout.next(primed), PLAYING);
    // Packet 2 never came, and 3 and 4 did.
    push_tones(&mut playout, &opus[3..], 3, 7, primed);
    // Its slot waits 60 ms for it, then makes it up.
    assert_eq!(playout.next(primed), Turn::Wait(LATE));
    assert_eq!(playout.next(primed + LATE / 2), Turn::Wait(LATE / 2));
    assert_eq!(playout.next(primed + LATE), CONCEALED);
    // Packet 3, which carried the concealment, still plays as itself.
    assert_eq!(playout.next(primed + LATE), PLAYING);
    assert_eq!(playout.waiting.len(), 1, "packet 4 waits its turn");
}

#[test]
fn an_out_of_order_packet_fills_the_gap_it_belongs_in() {
    let mut encoder = music();
    let opus = tones(&mut encoder, 5);
    let mut playout = Playout::new().unwrap();
    let now = Instant::now();
    push_tones(&mut playout, &opus[..3], 0, 7, now);
    assert_eq!(playout.next(now), PLAYING);
    // 4 comes before 3 does.
    let landing = playout.push(sound(4, 4 * SAMPLES as u32, 7, opus[4].clone(), now), now);
    assert_eq!(landing, Landing::InOrder);
    let landing = playout.push(sound(3, 3 * SAMPLES as u32, 7, opus[3].clone(), now), now);
    assert_eq!(landing, Landing::Reordered, "it goes in front of 4");
    for at in 1..5 {
        assert_eq!(playout.next(now), PLAYING, "frame {at}");
    }
    assert!(playout.waiting.is_empty());
}

#[test]
fn a_packet_that_comes_before_its_slot_is_made_up_plays() {
    let mut encoder = music();
    let opus = tones(&mut encoder, 5);
    let mut playout = Playout::new().unwrap();
    let now = Instant::now();
    push_tones(&mut playout, &opus[..2], 0, 7, now);
    // Two are short of the three that start it, so they play because the
    // first waited out PRIME.
    let primed = now + PRIME;
    assert_eq!(playout.next(primed), PLAYING);
    assert_eq!(playout.next(primed), PLAYING);
    // 2 hasn't come, and 3 and 4 have.
    push_tones(&mut playout, &opus[3..], 3, 7, primed);
    assert_eq!(
        playout.next(primed),
        Turn::Wait(LATE),
        "its slot waits for it"
    );
    // It comes within that wait, so it plays, and 3 and 4 after it.
    let later = primed + LATE / 2;
    let landing = playout.push(
        sound(2, 2 * SAMPLES as u32, 7, opus[2].clone(), later),
        later,
    );
    assert_eq!(landing, Landing::Reordered);
    for at in 2..5 {
        assert_eq!(playout.next(primed + LATE), PLAYING, "frame {at}");
    }
    assert!(playout.waiting.is_empty());
}

#[test]
fn the_packet_after_a_gap_still_plays_after_carrying_its_concealment() {
    // Voice mode is what turns Opus's forward error correction on, which
    // a stream's own encoder needn't send.
    let mut encoder =
        opus::Encoder::new(CHANNELS as u16, opus::Application::Voice, BITRATE).unwrap();
    let opus = tones(&mut encoder, 5);
    let mut playout = Playout::new().unwrap();
    let now = Instant::now();
    push_tones(&mut playout, &opus[..2], 0, 7, now);
    // Two are short of the three that start it, so they play because the
    // first waited out PRIME.
    let primed = now + PRIME;
    assert_eq!(playout.next(primed), PLAYING);
    assert_eq!(playout.next(primed), PLAYING);
    // Packet 2 is lost, and 3 and 4 came.
    push_tones(&mut playout, &opus[3..], 3, 7, primed);
    assert_eq!(playout.next(primed), Turn::Wait(LATE));
    assert_eq!(playout.next(primed + LATE), CONCEALED);
    assert_eq!(
        playout.waiting.front().map(|frame| frame.sequence),
        Some(3),
        "the packet that carried it isn't counted as played"
    );
    assert_eq!(playout.next(primed + LATE), PLAYING, "packet 3, as itself");
    assert_eq!(playout.waiting.front().map(|frame| frame.sequence), Some(4));
}

#[test]
fn an_undecodable_packet_still_gets_its_own_concealed_turn() {
    let mut encoder = music();
    let opus = tones(&mut encoder, 5);
    let mut playout = Playout::new().unwrap();
    let now = Instant::now();
    push_tones(&mut playout, &opus[..2], 0, 7, now);
    // Two are short of the three that start it, so they play because the
    // first waited out PRIME.
    let primed = now + PRIME;
    assert_eq!(playout.next(primed), PLAYING);
    assert_eq!(playout.next(primed), PLAYING);
    // Packet 2 is lost, and packet 3 is one libopus can't read: the try
    // at its forward error correction fails, so 2's slot is concealed
    // and 3 is left to play, and fail, on its own turn.
    let garbage = vec![0xff];
    playout.push(sound(3, 3 * SAMPLES as u32, 7, garbage, primed), primed);
    assert_eq!(playout.next(primed), Turn::Wait(LATE));
    assert_eq!(playout.next(primed + LATE), CONCEALED);
    assert_eq!(
        playout.waiting.front().map(|frame| frame.sequence),
        Some(3),
        "a failed decode is not swallowed"
    );
    assert!(
        matches!(playout.next(primed + LATE), Turn::Play { .. }),
        "it plays, and fails, on its own turn"
    );
    assert!(playout.waiting.is_empty());
    assert_eq!(playout.next, Some(4));
    // Sound after it plays as usual.
    let landing = playout.push(
        sound(4, 4 * SAMPLES as u32, 7, opus[4].clone(), primed),
        primed,
    );
    assert_eq!(landing, Landing::InOrder);
    assert_eq!(playout.next(primed + LATE), PLAYING);
}

#[test]
fn wraps_sequences_and_timestamps_without_starting_again() {
    let mut encoder = music();
    let opus = tones(&mut encoder, 4);
    let mut playout = Playout::new().unwrap();
    let now = Instant::now();
    // The sequences wrap the u16 as the timestamps wrap the u32.
    let sequences = [65_534u16, 65_535, 0, 1];
    let mut timestamp = u32::MAX - 2 * SAMPLES as u32;
    for (at, sequence) in sequences.iter().enumerate() {
        let frame = sound(*sequence, timestamp, 7, opus[at].clone(), now);
        assert_eq!(playout.push(frame, now), Landing::InOrder, "{sequence}");
        timestamp = timestamp.wrapping_add(SAMPLES as u32);
    }
    for at in 0..4 {
        assert_eq!(playout.next(now), PLAYING, "frame {at}");
    }
    assert!(playout.waiting.is_empty());
    assert_eq!(playout.counts.restarts, 0, "a wrap is not a restart");
}

#[test]
fn starts_again_on_another_ssrc_or_a_timestamp_jump() {
    let mut encoder = music();
    let opus = tones(&mut encoder, 8);
    let mut playout = Playout::new().unwrap();
    let now = Instant::now();
    push_tones(&mut playout, &opus[..3], 0, 7, now);
    for _ in 0..3 {
        assert_eq!(playout.next(now), PLAYING);
    }
    // Another SSRC is another stream: what waited means nothing to it.
    let landing = playout.push(sound(0, 0, 8, opus[3].clone(), now), now);
    assert_eq!(landing, Landing::Restart);
    assert_eq!(playout.next, None, "it waits to start again");
    assert_eq!(playout.waiting.len(), 1);
    // A sender that began again may keep its SSRC: a timestamp a second
    // away is what says so.
    push_tones(&mut playout, &opus[4..6], 1, 8, now);
    for _ in 0..3 {
        assert_eq!(playout.next(now), PLAYING);
    }
    let jump = 3 * SAMPLES as u32 + 48_000 + SAMPLES as u32;
    let landing = playout.push(sound(3, jump, 8, opus[6].clone(), now), now);
    assert_eq!(landing, Landing::Restart);
    assert_eq!(playout.next, None, "it waits to start again");
}

#[test]
fn goes_quiet_after_a_long_gap_and_starts_again_when_sound_comes() {
    let mut encoder = music();
    let opus = tones(&mut encoder, 9);
    let mut playout = Playout::new().unwrap();
    let now = Instant::now();
    push_tones(&mut playout, &opus[..3], 0, 7, now);
    for _ in 0..3 {
        assert_eq!(playout.next(now), PLAYING);
    }
    // Nothing more comes: its slot is made up for a while, then the
    // sender has stopped, and silence plays rather than sound that isn't
    // there.
    for missing in 1..GONE {
        assert_eq!(playout.next(now), CONCEALED, "{missing} packets missing");
    }
    assert_eq!(playout.next(now), SILENT);
    assert_eq!(playout.next, None, "it waits to start again");
    assert_eq!(playout.next(now), Turn::Wait(PRIME), "no sound to wait for");
    // The sender comes back where the silence left the stream: no jump.
    push_tones(&mut playout, &opus[3..6], 8, 7, now);
    assert_eq!(playout.next(now), PLAYING, "three frames start it again");
    assert_eq!(playout.counts.restarts, 0, "silence isn't a restart");
}

#[test]
fn drops_a_frame_that_waited_too_long_and_starts_again() {
    let mut encoder = music();
    let opus = tones(&mut encoder, 4);
    let mut playout = Playout::new().unwrap();
    let now = Instant::now();
    push_tones(&mut playout, &opus[..3], 0, 7, now);
    for _ in 0..3 {
        assert_eq!(playout.next(now), PLAYING);
    }
    // A frame that waited in the queue through a stall of 300 ms.
    let stalled = now.checked_sub(STALE + Duration::from_millis(20)).unwrap();
    let landing = playout.push(
        sound(3, 3 * SAMPLES as u32, 7, opus[3].clone(), stalled),
        now,
    );
    assert_eq!(landing, Landing::Late);
    assert_eq!(playout.next, None, "a stalled player starts again");
    assert!(playout.waiting.is_empty(), "nothing old waits to replay");
}
