//! How a call's thread reads its socket and counts its ticks around a
//! speaker's playout.

use super::*;

/// The RTP timestamp of a sender's packet `sequence`, one 20 ms frame a
/// packet.
fn at(sequence: u16) -> u32 {
    u32::from(sequence) * FRAME as u32
}

fn tone(encoder: &mut opus::Encoder, frame: usize) -> Vec<u8> {
    let pcm: Vec<f32> = (0..FRAME)
        .map(|at| {
            ((frame * FRAME + at) as f32 * 330.0 * std::f32::consts::TAU / 48_000.0).sin() * 0.5
        })
        .collect();
    let mut packet = vec![0; 1500];
    let length = encoder.encode_float(&pcm, &mut packet).unwrap();
    packet.truncate(length);
    packet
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
            if speaker.playout.is_late(sequence) {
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
    speakers.get_mut(&1).unwrap().playout.concealed = 3;
    diagnostics.log(&mut speakers);
    assert_eq!(speakers[&1].playout.concealed, 0);
    assert_eq!(diagnostics.mic_frames, 0);
}
