//! Tests of trimming a fast sender and of loss.

use super::*;

#[test]
fn a_fast_sender_is_trimmed_and_skipped_but_not_lost() {
    let mut encoder = music();
    let turns = 200;
    let opus = tones(&mut encoder, turns * 20 / 19 + 2);
    let mut playout = Playout::new().unwrap();
    let start = Instant::now();
    // A sender 5 % fast: a frame every 19 ms of the 20 ms it should be.
    // The queue fills a little each turn until its bound trims it, and
    // the turns the queue has to spare take a quiet one unheard.
    let mut sent = 0;
    for turn in 0..turns {
        let now = start + Duration::from_millis(20) * turn as u32;
        while sent * 19 <= turn * 20 {
            let sequence = sent as u16;
            let timestamp = u32::from(sequence) * SAMPLES as u32;
            playout.push(sound(sequence, timestamp, 7, opus[sent].clone(), now), now);
            sent += 1;
        }
        playout.next(now);
    }
    assert!(playout.counts.trimmed > 0, "the bound kept the delay down");
    assert!(playout.counts.skipped > 0, "and a spare turn went unheard");
    assert_eq!(
        playout.counts.lost, 0,
        "every number came, so none of this is loss"
    );
    assert_eq!(playout.counts.starved, 0, "and the queue never ran dry");
    assert_eq!(playout.counts.restarts, 0, "the sender kept its numbering");
}

#[test]
fn a_skipped_frame_shortens_playback_instead_of_playing_silence() {
    let mut encoder = music();
    let turns = 200;
    let opus = tones(&mut encoder, turns * 20 / 19 + 2);
    let mut playout = Playout::new().unwrap();
    let start = Instant::now();
    // A sender 5 % fast, its packets and the player's turns on clocks the
    // test keeps: a frame every 19 ms of the 20 ms a turn plays, so the
    // queue fills until its bound trims it and the drift control takes a
    // frame on the turns the queue has to spare.
    let mut sent = 0;
    let mut played = 0u64;
    let mut skips = 0u64;
    for turn in 0..turns {
        let now = start + Duration::from_millis(20) * turn as u32;
        while sent * 19 <= turn * 20 {
            let sequence = sent as u16;
            let timestamp = u32::from(sequence) * SAMPLES as u32;
            playout.push(sound(sequence, timestamp, 7, opus[sent].clone(), now), now);
            sent += 1;
        }
        let skipped = playout.counts.skipped;
        if let Turn::Play { at, samples, of } = playout.next(now) {
            assert_eq!(samples, SAMPLES, "a 20 ms packet is a turn; turn {turn}");
            if of == Played::Frame {
                played += 1;
                assert!(
                    playout.pcm[at..at + samples * CHANNELS]
                        .iter()
                        .any(|&sample| sample != 0),
                    "turn {turn}: a frame played is the frame that came"
                );
            }
            if playout.counts.skipped > skipped {
                skips += 1;
                // The frame the drift control took is gone from the
                // output: this turn goes to the sound after it, not to
                // silence standing in for what was dropped.
                assert_ne!(
                    of,
                    Played::Silence,
                    "turn {turn}: a skipped frame must not cost a turn of silence"
                );
            }
        }
        assert!(
            playout.held() <= MOST_SAMPLES,
            "turn {turn}: {} samples held, not a queue growing with the mismatch",
            playout.held()
        );
    }
    assert!(skips > 0, "the drift control took a frame");
    assert_eq!(
        skips, playout.counts.skipped,
        "each skip cost one turn at most"
    );
    // What input took and output spent, in turns: every frame taken is one
    // turn of sound, and a skipped one no turn at all, so the output is
    // shorter than the input by exactly what was skipped. That shorter
    // output is the drift caught up with.
    assert_eq!(
        played + skips,
        playout.counts.played,
        "{} turns played and {} skipped, of {} frames taken",
        played,
        skips,
        playout.counts.played
    );
}

#[test]
fn a_slow_sender_starves_the_playhead_rather_than_losing_packets() {
    let mut encoder = music();
    let turns = 200;
    let opus = tones(&mut encoder, turns);
    let mut playout = Playout::new().unwrap();
    let start = Instant::now();
    // A sender 5 % slow: a frame every 21 ms of the 20 ms it should be,
    // so a turn every so often has nothing to play.
    let mut sent = 0;
    for turn in 0..turns {
        let now = start + Duration::from_millis(20) * turn as u32;
        while sent * 21 <= turn * 20 {
            let sequence = sent as u16;
            let timestamp = u32::from(sequence) * SAMPLES as u32;
            playout.push(sound(sequence, timestamp, 7, opus[sent].clone(), now), now);
            sent += 1;
        }
        playout.next(now);
        assert!(playout.waiting.len() <= MOST, "the queue doesn't grow");
        assert!(
            playout.held() <= MOST_SAMPLES,
            "{} samples held at turn {turn}",
            playout.held()
        );
    }
    assert!(playout.counts.starved > 0, "the playhead ran dry");
    assert_eq!(
        playout.counts.late, 0,
        "and waited where it was, so the sound it outran still played"
    );
    assert_eq!(
        playout.counts.lost, 0,
        "the sender skipped no number: it's slow, not lossy"
    );
    assert_eq!(
        playout.counts.trimmed, 0,
        "nothing arrives too fast to play"
    );
    assert_eq!(playout.counts.restarts, 0, "a slow sender isn't a new one");
    assert!(
        playout.counts.played > (turns * 3 / 4) as u64,
        "and sound plays through it"
    );
}

#[test]
fn a_lossy_stream_reports_loss_and_no_trimming() {
    let mut encoder = music();
    let opus = tones(&mut encoder, 8);
    let mut playout = Playout::new().unwrap();
    let now = Instant::now();
    // Three start it, and four more play on their own turns, so the
    // playhead is at 5 with the queue empty behind it.
    push_tones(&mut playout, &opus[..3], 0, 7, now);
    assert_eq!(playout.next(now), PLAYING, "three start it");
    push_tones(&mut playout, &opus[3..5], 3, 7, now);
    for frame in 1..5 {
        assert_eq!(playout.next(now), PLAYING, "frame {frame}");
    }
    // 5 and 6 never come and 7 does: a gap in the sender's numbering
    // with sound after it, which is what loss looks like.
    push_tones(&mut playout, &opus[7..], 7, 7, now);
    assert_eq!(playout.next(now), Turn::Wait(LATE), "its slot waits for it");
    assert_eq!(playout.next(now + LATE), CONCEALED, "5 is made up");
    assert_eq!(playout.next(now + LATE), CONCEALED, "and 6");
    assert_eq!(playout.next(now + LATE), PLAYING, "then 7 plays");
    assert_eq!(playout.counts.lost, 2, "both gaps are loss");
    assert_eq!(playout.counts.trimmed, 0, "nothing came too fast to hold");
    assert_eq!(playout.counts.starved, 0, "the playhead never ran dry");
    assert_eq!(playout.counts.skipped, 0, "and nothing went unheard");
    assert_eq!(playout.counts.restarts, 0, "the sender kept sending");
}

#[test]
fn a_bound_emptied_slot_is_trimming_not_loss() {
    let mut encoder = music();
    let opus = tones(&mut encoder, MOST * 3);
    let mut playout = Playout::new().unwrap();
    let now = Instant::now();
    push_tones(&mut playout, &opus[..START], 0, 7, now);
    assert_eq!(playout.next(now), PLAYING, "three start it");
    // A burst from a sender that outran the playout: everything past the
    // queue's bounds goes, and those numbers can never come again.
    push_tones(&mut playout, &opus[START..], START as u16, 7, now);
    assert!(playout.counts.trimmed > 0, "the bounds dropped the far end");
    // What's left plays, and then the emptied slots are made up at
    // once: none of them is counted as a number the sender skipped, and
    // the run of them is what says the playout should wait for sound it
    // can play rather than chase what its own bound threw away.
    for frame in 1..=MOST as u16 {
        assert_eq!(playout.next(now), PLAYING, "frame {frame}");
    }
    for slot in MOST + 1..MOST + usize::from(GONE) {
        assert_eq!(playout.next(now), CONCEALED, "trimmed slot {slot}");
    }
    assert_eq!(playout.next(now), SILENT, "then it waits for sound");
    assert_eq!(playout.next, None);
    assert_eq!(
        playout.counts.trimmed,
        (MOST * 2 - 1) as u64,
        "each dropped frame is counted once"
    );
    assert_eq!(playout.counts.lost, 0, "not one of them is the link's");
    assert_eq!(playout.counts.starved, 0, "nor a playhead outrun");
}

#[test]
fn a_frame_longer_than_the_room_is_clamped_to_it() {
    let mut playout = Playout::new().unwrap();
    let room = playout.pcm.len();
    // More to play than `pcm` holds, which a decoder that overran its
    // buffer would leave: the slices stop at the room there is.
    let start = room - CHANNELS * 100;
    playout.left = start..room + CHANNELS * 100;
    assert_eq!(
        playout.next(Instant::now()),
        Turn::Play {
            at: start,
            samples: 100,
            of: Played::Frame
        }
    );
}
