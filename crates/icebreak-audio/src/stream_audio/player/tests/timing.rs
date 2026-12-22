//! Tests of priming, the bound and the length of a packet.

use super::*;

#[test]
fn primes_on_three_frames_or_a_hundred_ms_of_one() {
    let mut encoder = music();
    let opus = tones(&mut encoder, 3);
    let mut playout = Playout::new().unwrap();
    let now = Instant::now();
    assert_eq!(
        playout.push(sound(0, 0, 7, opus[0].clone(), now), now),
        Landing::InOrder
    );
    assert_eq!(
        playout.next(now),
        Turn::Wait(PRIME),
        "one frame isn't enough"
    );
    push_tones(&mut playout, &opus[1..3], 1, 7, now);
    assert_eq!(playout.next(now), PLAYING, "three are");
    // One that came alone starts once it has waited 100 ms.
    playout.reset();
    assert_eq!(
        playout.push(sound(5, 0, 7, opus[0].clone(), now), now),
        Landing::InOrder
    );
    assert_eq!(playout.next(now), Turn::Wait(PRIME));
    assert_eq!(playout.next(now + PRIME / 2), Turn::Wait(PRIME / 2));
    assert_eq!(playout.next(now + PRIME), PLAYING);
}

#[test]
fn keeps_at_most_most_frames_and_plays_the_newest() {
    let mut encoder = music();
    let opus = tones(&mut encoder, MOST + 5);
    let mut playout = Playout::new().unwrap();
    let now = Instant::now();
    push_tones(&mut playout, &opus, 0, 7, now);
    assert_eq!(playout.waiting.len(), MOST, "the oldest went");
    assert_eq!(playout.waiting.front().map(|frame| frame.sequence), Some(5));
    // All of that piled up before sound started: only what starts it is kept,
    // the newest.
    assert_eq!(playout.next(now), PLAYING);
    assert_eq!(
        playout.waiting.front().map(|frame| frame.sequence),
        Some((MOST + 5 - START + 1) as u16),
    );
    assert_eq!(playout.counts.skipped, (MOST - START) as u64);
}

#[test]
fn plays_a_sixty_ms_packet_over_three_turns() {
    let mut encoder = music();
    // A music bot passing a source's Opus through can send 60 ms packets.
    let pcm: Vec<f32> = (0..FRAME * 3)
        .map(|sample| (sample as f32 * 0.01).sin() * 0.25)
        .collect();
    let opus: Vec<Vec<u8>> = (0..START)
        .map(|_| {
            let mut packet = vec![0; 4000];
            let length = encoder.encode_float(&pcm, &mut packet).unwrap();
            packet.truncate(length);
            packet
        })
        .collect();
    let mut playout = Playout::new().unwrap();
    let now = Instant::now();
    for (at, frame) in opus.into_iter().enumerate() {
        let timestamp = (at * SAMPLES * 3) as u32;
        playout.push(sound(at as u16, timestamp, 7, frame, now), now);
    }
    for turn in 0..START * 3 {
        assert_eq!(
            playout.next(now),
            Turn::Play {
                at: (turn % 3) * FRAME,
                samples: SAMPLES,
                of: Played::Frame,
            },
            "turn {turn}: each 20 ms plays from where the one before left off"
        );
        assert_eq!(
            playout.waiting.len(),
            START - 1 - turn / 3,
            "a packet plays over three turns; turn {turn}"
        );
    }
}

#[test]
fn a_sixty_ms_packet_plays_each_of_its_parts_once_at_any_volume() {
    let mut encoder = music();
    // Three 20 ms stretches that can't be mistaken for each other, so a
    // turn that played the start of the packet again says so in the PCM
    // itself and not only in the count of turns.
    let pcm: Vec<f32> = (0..FRAME * 3)
        .map(|sample| match sample / FRAME {
            0 => 0.5,
            1 => -0.25,
            _ => 0.125,
        })
        .collect();
    let packet = {
        let mut opus = vec![0; 4000];
        let length = encoder.encode_float(&pcm, &mut opus).unwrap();
        opus.truncate(length);
        opus
    };
    let mut playout = Playout::new().unwrap();
    let now = Instant::now();
    for at in 0..START {
        let timestamp = (at * SAMPLES * 3) as u32;
        playout.push(sound(at as u16, timestamp, 7, packet.clone(), now), now);
    }
    // What the packet holds, decoded in the same order the player decodes
    // it, so that every sample emitted can be compared with the one it
    // should have played: a whole packet is three turns of three different
    // 20 ms stretches, each scaled once.
    let mut reference = opus::Decoder::new(CHANNELS as u16).unwrap();
    let mut expected = vec![0; FRAME * 3 * START];
    for at in 0..START {
        let decoded = reference
            .decode(&packet, &mut expected[at * FRAME * 3..], false)
            .unwrap();
        assert_eq!(decoded, SAMPLES * 3, "a packet of three turns");
    }
    let volume = 0.5;
    let mut played = Vec::new();
    for turn in 0..START * 3 {
        let Turn::Play { at, samples, of } = playout.next(now) else {
            panic!("turn {turn}: a primed playout plays");
        };
        assert_eq!(
            (at, samples, of),
            ((turn % 3) * FRAME, SAMPLES, Played::Frame)
        );
        let mut chunk = playout.pcm[at..at + samples * CHANNELS].to_vec();
        scale(&mut chunk, volume);
        played.push(chunk);
    }
    for (turn, chunk) in played.iter().enumerate() {
        let mut once = expected[turn * FRAME..][..FRAME].to_vec();
        scale(&mut once, volume);
        assert_eq!(chunk, &once, "turn {turn}: exactly this 20 ms, scaled once");
    }
    // The three turns of one packet are three different stretches: not
    // its first 20 ms three times.
    assert_ne!(played[0], played[1], "the second turn is not the first");
    assert_ne!(played[1], played[2], "and the third is not the second");
}

#[test]
fn a_sixty_ms_packet_stream_is_held_by_time_not_frame_count() {
    let mut encoder = music();
    let opus: Vec<Vec<u8>> = (0..MOST).map(|at| long(&mut encoder, at)).collect();
    let mut playout = Playout::new().unwrap();
    let now = Instant::now();
    // Ten 60 ms frames are 600 ms of sound. A queue that only counted
    // frames would hold all of them, three times the delay a 20 ms
    // stream is held to, and play it all a second late.
    for (at, frame) in opus.into_iter().enumerate() {
        let timestamp = (at * SAMPLES * 3) as u32;
        playout.push(sound(at as u16, timestamp, 7, frame, now), now);
        assert!(
            playout.held() <= MOST_SAMPLES,
            "{} samples held after {} frames",
            playout.held(),
            at + 1
        );
        assert!(playout.waiting.len() <= MOST, "room for them all");
    }
    // Three of the ten are the little under 200 ms that's left, all at
    // the newest end: the oldest went to make room.
    assert_eq!(playout.waiting.len(), 3);
    assert_eq!(playout.waiting.front().map(|frame| frame.sequence), Some(7));
    assert!(
        playout.counts.trimmed > 0,
        "the time bound did the dropping"
    );
}

#[test]
fn a_bound_drops_the_sound_that_came_early_not_the_playhead() {
    let mut encoder = music();
    let opus = tones(&mut encoder, MOST + 6);
    let mut playout = Playout::new().unwrap();
    let now = Instant::now();
    push_tones(&mut playout, &opus[..START], 0, 7, now);
    assert_eq!(playout.next(now), PLAYING, "two frames start it");
    assert_eq!(playout.next, Some(1), "and the playhead is at the second");
    push_tones(&mut playout, &opus[START..MOST], START as u16, 7, now);
    // Six more come before its turn: the ones furthest ahead are the
    // sound that came too early to play in time, so they're the ones to
    // go, and the playhead's own packet is never one of them.
    push_tones(&mut playout, &opus[MOST..], MOST as u16, 7, now);
    assert_eq!(playout.next, Some(1), "the playhead didn't skip");
    assert_eq!(playout.waiting.front().map(|frame| frame.sequence), Some(1));
    assert_eq!(
        playout.waiting.back().map(|frame| frame.sequence),
        Some(MOST as u16),
        "the newest went, and what's left is still in order"
    );
    assert!(playout.held() <= MOST_SAMPLES);
    assert!(playout.waiting.len() <= MOST);
    assert_eq!(playout.counts.trimmed, 5, "the five dropped are counted");
    // What's left plays through without a gap or a wait: nothing was
    // taken out of the middle of it.
    for sequence in 1..=MOST {
        assert_eq!(playout.next(now), PLAYING, "frame {sequence}");
    }
    assert!(playout.waiting.is_empty());
}

#[test]
fn a_fast_sender_has_its_delay_trimmed_rather_than_raised() {
    let mut encoder = music();
    let opus = tones(&mut encoder, MOST * 3 * 3);
    let mut playout = Playout::new().unwrap();
    let now = Instant::now();
    // Three frames arrive a turn where one plays, as a sender whose clock
    // runs at three times the playout's: the queue, and the delay with it,
    // would grow two turns a turn without a bound.
    for (at, frame) in opus.into_iter().enumerate() {
        let sequence = at as u16;
        let timestamp = u32::from(sequence) * SAMPLES as u32;
        playout.push(sound(sequence, timestamp, 7, frame, now), now);
        assert!(
            playout.held() <= MOST_SAMPLES,
            "{} samples held after {} frames",
            playout.held(),
            at + 1
        );
        assert!(
            playout.waiting.len() <= MOST,
            "{} frames after {}",
            playout.waiting.len(),
            at + 1
        );
        if at % 3 == 2 {
            let turn = playout.next(now);
            assert!(matches!(turn, Turn::Play { .. }), "{at}: {turn:?}");
        }
    }
    assert!(playout.counts.trimmed > 0, "the bound trimmed the surplus");
    assert_eq!(
        playout.counts.lost, 0,
        "every number came, so none of this is loss"
    );
    // What's left plays out and empties, so the delay it was held to
    // doesn't stay raised once the sender stops outrunning the player.
    for _ in 0..MOST + usize::from(GONE) {
        playout.next(now);
    }
    assert!(playout.waiting.is_empty(), "the queue drained");
    assert_eq!(playout.held(), 0, "and holds nothing");
}
