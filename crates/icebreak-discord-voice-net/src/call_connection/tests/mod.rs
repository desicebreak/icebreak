mod dropped_packets_play_as;

/// The RTP timestamp of a sender's packet `sequence`, one 20 ms frame a
/// packet.
fn at(sequence: u16) -> u32 {
    u32::from(sequence) * FRAME as u32
}

use super::*;

#[cfg(windows)]
#[test]
fn voice_recovery_retries_after_a_winsock_dns_error() {
    let dns_error = io::Error::from_raw_os_error(11001);
    let error = anyhow::Error::new(Box::new(WebSocketError::Io(dns_error)))
        .context("couldn't reach the voice server");

    assert!(retryable_open(&error));
}

#[test]
fn a_tick_takes_only_a_whole_frame_of_the_microphone() {
    let mut pcm = vec![1.0; FRAME * 2];
    let mut buffer: VecDeque<f32> = (0..FRAME).map(|at| at as f32).collect();
    assert!(!take_frame(&mut buffer, &mut pcm));
    assert_eq!(buffer.len(), FRAME, "what waited stays for the next tick");
    buffer.extend((FRAME..FRAME * 3).map(|at| at as f32));
    assert!(take_frame(&mut buffer, &mut pcm));
    // Interleaved as it waited: a stereo microphone's channels stay
    // apart, and a mono one comes already in both.
    assert_eq!(&pcm[..4], &[0.0, 1.0, 2.0, 3.0]);
    assert_eq!(pcm[FRAME * 2 - 1], (FRAME * 2 - 1) as f32);
    assert_eq!(buffer.front(), Some(&(FRAME as f32 * 2.0)));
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

#[test]
fn a_speaker_waits_reorders_conceals_and_stops() {
    let mut encoder = opus::Encoder::new(1, opus::Application::Voice, BITRATE).unwrap();
    let mut speaker = Speaker::new(7).unwrap();
    let packets: Vec<Vec<u8>> = (0..8).map(|frame| tone(&mut encoder, frame)).collect();
    // Two packets aren't enough to start.
    speaker.push(65_534, at(65_534), packets[0].clone());
    speaker.push(65_535, at(65_535), packets[1].clone());
    assert!(speaker.next().is_none(), "waits for 60 ms");
    // The fourth arrives before the third, across the wrap.
    speaker.push(1, at(1), packets[3].clone());
    speaker.push(0, at(0), packets[2].clone());
    for _ in 0..4 {
        assert_eq!(speaker.next().map(<[i16]>::len), Some(FRAME * 2));
    }
    assert!(speaker.waiting.is_empty());
    // A packet that comes too late is dropped, not played.
    speaker.push(65_535, at(65_535), packets[1].clone());
    assert!(speaker.waiting.is_empty());
    // Packet 2 is lost: it's concealed from packet 3's error correction.
    speaker.push(3, at(3), packets[5].clone());
    assert!(speaker.next().is_some(), "packet 2, rebuilt");
    assert!(speaker.next().is_some(), "packet 3");
    // Then silence: concealed briefly, then the speaker stops.
    let played = std::iter::from_fn(|| speaker.next().map(|_| ())).count();
    assert_eq!(played, usize::from(GONE) - 1);
    assert!(speaker.next.is_none());
}

#[test]
fn a_broken_packet_plays_concealment_rather_than_leaving_a_hole() {
    // A packet Opus can't read is a missing frame, not a frame of silence:
    // the mix hears the sound carry on from the last frame that played,
    // where a hole would be 20 ms of nothing in the middle of a word.
    let mut encoder = opus::Encoder::new(1, opus::Application::Voice, BITRATE).unwrap();
    let mut speaker = Speaker::new(7).unwrap();
    let packets: Vec<Vec<u8>> = (0..6).map(|frame| tone(&mut encoder, frame)).collect();
    for sequence in 0..START as u16 {
        speaker.push(
            sequence,
            at(sequence),
            packets[usize::from(sequence)].clone(),
        );
    }
    let mut played = Vec::new();
    for _ in 0..START {
        played.push(speaker.next().expect("a packet to play").to_vec());
    }
    speaker.push(START as u16, at(START as u16), vec![0xff]);
    let concealed = speaker
        .next()
        .expect("a broken packet still gets its 20 ms")
        .to_vec();
    assert_eq!(concealed.len(), FRAME * 2);
    assert!(
        concealed.iter().any(|&sample| sample != 0),
        "the slot was silence, not concealment"
    );
    assert_ne!(
        concealed,
        played[START - 1],
        "the slot replayed the frame before it"
    );
    // The broken packet was its own slot, so the sound after it plays.
    assert!(speaker.waiting.is_empty());
    speaker.push(START as u16 + 1, at(START as u16 + 1), packets[4].clone());
    assert!(speaker.next().is_some(), "packet 4 plays as itself");
}

#[test]
fn a_missing_packet_beside_a_broken_one_is_concealed_not_replayed() {
    // Packet 3 is lost and packet 4, which would carry its forward error
    // correction, can't be read: 3's slot is made up from the sound
    // before it rather than played again, and 4 gets its own concealing
    // turn, which is Opus's promise for a packet it can't read.
    let mut encoder = opus::Encoder::new(1, opus::Application::Voice, BITRATE).unwrap();
    let mut speaker = Speaker::new(7).unwrap();
    let packets: Vec<Vec<u8>> = (0..6).map(|frame| tone(&mut encoder, frame)).collect();
    for sequence in 0..START as u16 {
        speaker.push(
            sequence,
            at(sequence),
            packets[usize::from(sequence)].clone(),
        );
    }
    let mut played = Vec::new();
    for _ in 0..START {
        played.push(speaker.next().expect("a packet to play").to_vec());
    }
    speaker.push(4, at(4), vec![0xff]);
    let concealed = speaker.next().expect("3's slot, made up").to_vec();
    assert_eq!(concealed.len(), FRAME * 2);
    assert_ne!(concealed, played[START - 1], "3's slot replayed packet 2");
    assert_eq!(
        speaker.next().map(<[i16]>::len),
        Some(FRAME * 2),
        "4's slot, made up too"
    );
    assert!(speaker.waiting.is_empty());
    speaker.push(5, at(5), packets[5].clone());
    assert!(speaker.next().is_some(), "packet 5 plays as itself");
}

#[test]
fn the_end_of_speech_plays_to_the_last_frame() {
    // 1.5 s of speech, a word dying away at -45 dBFS, then the five
    // silent frames Discord's clients send as they stop, one packet a
    // tick. None is skipped: the 40 ms waiting is the cushion, not a
    // surplus, and the dying word isn't quiet enough to go unheard.
    let mut encoder = opus::Encoder::new(1, opus::Application::Voice, BITRATE).unwrap();
    let mut speaker = Speaker::new(7).unwrap();
    let mut packets: Vec<Vec<u8>> = (0..75).map(|frame| tone(&mut encoder, frame)).collect();
    for frame in 75..78 {
        let pcm: Vec<f32> = (0..FRAME)
            .map(|at| ((frame * FRAME + at) as f32 * 0.04).sin() * 0.008)
            .collect();
        let mut packet = vec![0; 1500];
        let length = encoder.encode_float(&pcm, &mut packet).unwrap();
        packet.truncate(length);
        packets.push(packet);
    }
    packets.extend(std::iter::repeat_n(
        SILENCE.to_vec(),
        usize::from(SILENT_FRAMES),
    ));
    let mut played = 0;
    for tick in 0..packets.len() + 20 {
        if let Some(packet) = packets.get(tick) {
            speaker.push(tick as u16, at(tick as u16), packet.clone());
        }
        played += usize::from(speaker.next().is_some());
    }
    // Then concealed briefly before the speaker stops.
    assert_eq!(played, packets.len() + usize::from(GONE) - 1);
}

#[test]
fn a_late_packet_is_concealed_then_played() {
    let mut encoder = opus::Encoder::new(1, opus::Application::Voice, BITRATE).unwrap();
    let mut speaker = Speaker::new(7).unwrap();
    let packets: Vec<Vec<u8>> = (0..5).map(|frame| tone(&mut encoder, frame)).collect();
    for sequence in 0..3 {
        speaker.push(
            sequence,
            at(sequence),
            packets[usize::from(sequence)].clone(),
        );
    }
    for _ in 0..3 {
        assert!(speaker.next().is_some());
    }
    // Packet 3 is late: its 20 ms is concealed rather than silent.
    let concealed = speaker.next().expect("a concealed frame");
    assert!(concealed.iter().any(|sample| *sample != 0));
    // It comes, and plays next, with packet 4 waiting behind it.
    speaker.push(3, at(3), packets[3].clone());
    speaker.push(4, at(4), packets[4].clone());
    assert!(speaker.next().is_some());
    assert_eq!(speaker.next, Some(4));
    assert_eq!(speaker.waiting.len(), 1);
}

#[test]
fn a_skipped_frame_fades_into_the_next() {
    let skipped = [1000i16; SPLICE * CHANNELS];
    let mut next = vec![-1000i16; FRAME * CHANNELS];
    splice(&skipped, &mut next);
    assert_eq!(&next[..2], &[1000, 1000]);
    assert!(next.windows(2).all(|pair| pair[1] <= pair[0]), "no jump");
    assert!(
        next[SPLICE * CHANNELS..]
            .iter()
            .all(|sample| *sample == -1000)
    );
}

/// A skipped frame's start carries on from the frame that played before
/// it, as the decoder made it right after, so the splice starts where
/// playing left off: even into a frame of the opposite phase, it moves
/// no faster than the tone itself.
#[test]
fn a_splice_carries_on_from_what_played() {
    let mut encoder = opus::Encoder::new(1, opus::Application::Voice, BITRATE).unwrap();
    let mut speaker = Speaker::new(7).unwrap();
    // A tone, inverted from frame 4, which plays in frame 3's place.
    for sequence in 0..6u16 {
        let sign = if sequence >= 4 { -1.0 } else { 1.0 };
        let pcm: Vec<f32> = (0..FRAME)
            .map(|at| {
                let at = usize::from(sequence) * FRAME + at;
                sign * (at as f32 * 330.0 * std::f32::consts::TAU / 48_000.0).sin() * 0.5
            })
            .collect();
        let mut packet = vec![0; 1500];
        let length = encoder.encode_float(&pcm, &mut packet).unwrap();
        packet.truncate(length);
        speaker.push(sequence, at(sequence), packet);
    }
    let mut played: Vec<i16> = Vec::new();
    for _ in 0..3 {
        played.extend_from_slice(speaker.next().unwrap());
    }
    // Frames to spare for a whole second: the next one goes.
    speaker.surplus = Surplus::with_cushion(START - 1);
    for _ in 0..50 {
        speaker.surplus.note(10);
    }
    played.extend_from_slice(speaker.next().unwrap());
    assert_eq!(speaker.next, Some(5), "frame 3 was skipped");
    let steps = |samples: &[i16]| {
        samples
            .iter()
            .zip(&samples[CHANNELS..])
            .map(|(a, b)| (i32::from(*b) - i32::from(*a)).abs())
            .max()
            .unwrap()
    };
    let joined = 3 * FRAME * CHANNELS;
    // The tone's own steps, after the decoder settles.
    let tone = steps(&played[FRAME * CHANNELS..joined]);
    let splice = steps(&played[joined - CHANNELS..joined + SPLICE * CHANNELS + CHANNELS]);
    assert!(
        splice <= tone * 5 / 4,
        "the splice steps {splice}, the tone {tone}"
    );
}

#[test]
fn a_long_packet_plays_over_as_many_ticks() {
    // A music bot passing a source's Opus through can send 60 ms
    // packets: each plays as three 20 ms frames, then the next.
    let mut encoder = opus::Encoder::new(2, opus::Application::Audio, BITRATE).unwrap();
    let mut speaker = Speaker::new(7).unwrap();
    let music: Vec<f32> = (0..FRAME * 3 * 2)
        .map(|at| (at as f32 * 0.01).sin() * 0.25)
        .collect();
    for sequence in 0..START as u16 {
        let mut packet = vec![0; 4000];
        let length = encoder.encode_float(&music, &mut packet).unwrap();
        packet.truncate(length);
        speaker.push(sequence, at(sequence), packet);
    }
    for tick in 0..START * 3 {
        assert_eq!(
            speaker.next().map(<[i16]>::len),
            Some(FRAME * 2),
            "tick {tick}"
        );
        assert_eq!(speaker.waiting.len(), START - 1 - tick / 3);
    }
}

#[test]
fn learns_whose_audio_from_speaking_and_video_messages() {
    let (frames, _) = channel::sync_channel(1);
    let mut media = Media::new(frames, Arc::default(), Arc::default()).unwrap();
    media.learn(5, &json!({"user_id": "7", "ssrc": 100, "speaking": 1}));
    // Already talking when Icebreak joined: only op 12 names their audio.
    media.learn(
        12,
        &json!({"user_id": "8", "audio_ssrc": 200, "video_ssrc": 0, "streams": []}),
    );
    media.learn(
        12,
        &json!({"user_id": "9", "audio_ssrc": 0, "video_ssrc": 0}),
    );
    assert_eq!(media.users, HashMap::from([(100, 7), (200, 8)]));
}

/// A priority speaker plays everyone else quieter while they talk, and
/// only while their last speaking message said so.
#[test]
fn a_priority_speaker_plays_everyone_else_quieter() {
    let (frames, _) = channel::sync_channel(1);
    let mut media = Media::new(frames, Arc::default(), Arc::default()).unwrap();
    media.learn(5, &json!({"user_id": "7", "ssrc": 100, "speaking": 1 | 4}));
    media.learn(5, &json!({"user_id": "8", "ssrc": 200, "speaking": 1}));
    let voice = [1000_i16; 4];
    let quieter = ducked(&[(7, &voice[..]), (8, &voice[..])], &media.priority).unwrap();
    assert_eq!(quieter, [(7, voice.to_vec()), (8, vec![100; 4])]);
    assert!(
        ducked(&[(8, &voice[..])], &media.priority).is_none(),
        "nobody's quieter while the priority speaker is silent"
    );
    media.learn(5, &json!({"user_id": "7", "ssrc": 100, "speaking": 1}));
    assert!(media.priority.is_empty(), "no longer a priority speaker");
    media.learn(5, &json!({"user_id": "7", "ssrc": 100, "speaking": 2 | 4}));
    assert!(media.priority.is_empty(), "priority counts only by voice");
}

/// Someone who leaves stops playing and showing as speaking at once,
/// rather than for as long as their buffered audio and its concealment
/// last, their SSRC no longer names them, and a priority speaker who
/// left no longer makes everyone else quieter.
#[test]
fn someone_who_left_is_no_longer_heard() {
    let (frames, _) = channel::sync_channel(1);
    let mut media = Media::new(frames, Arc::default(), Arc::default()).unwrap();
    media.learn(5, &json!({"user_id": "7", "ssrc": 100, "speaking": 1 | 4}));
    media.learn(5, &json!({"user_id": "8", "ssrc": 200, "speaking": 1}));
    for (ssrc, user) in [(100, 7), (200, 8)] {
        media.speakers.insert(ssrc, Speaker::new(user).unwrap());
    }
    media.learn(13, &json!({"user_id": "7"}));
    assert_eq!(media.users, HashMap::from([(200, 8)]));
    assert_eq!(media.speakers.keys().copied().collect::<Vec<_>>(), [200]);
    assert!(media.priority.is_empty(), "a priority speaker who left");
}

/// Plays `seconds` of someone talking without a pause, their packets
/// sent `ppm` slower than the ticks (faster if negative) and each
/// arriving up to `jitter` ms late, and returns how many came too late
/// to play and the most that waited.
fn talk_without_a_pause(ppm: f64, jitter: u64, seconds: u64) -> (usize, usize) {
    let mut encoder = opus::Encoder::new(1, opus::Application::Voice, BITRATE).unwrap();
    let mut speaker = Speaker::new(7).unwrap();
    // Speech has quiet moments: 60 ms in every 200 here.
    let packets: Vec<Vec<u8>> = (0..50)
        .map(|frame| {
            if frame % 10 >= 7 {
                let mut packet = vec![0; 1500];
                let length = encoder.encode_float(&[0.0; FRAME], &mut packet).unwrap();
                packet.truncate(length);
                packet
            } else {
                tone(&mut encoder, frame)
            }
        })
        .collect();
    let mut random = 12_345u64;
    let mut arrivals: Vec<(u64, u16)> = (0..seconds * 50)
        .map(|index| {
            random = random
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            let late = (random >> 33) % (jitter * 1000 + 1);
            let sent = (index as f64 * 20_000.0 * (1.0 + ppm * 1e-6)) as u64;
            (sent + late, index as u16)
        })
        .collect();
    arrivals.sort();
    let (mut late, mut most) = (0, 0);
    let mut arrivals = arrivals.into_iter().peekable();
    for tick in 0..seconds * 50 {
        while let Some((_, sequence)) = arrivals.next_if(|(at, _)| *at <= tick * 20_000) {
            if speaker.next.is_some_and(|next| before(sequence, next)) {
                late += 1;
            }
            speaker.push(
                sequence,
                at(sequence),
                packets[usize::from(sequence) % 50].clone(),
            );
        }
        most = most.max(speaker.waiting.len());
        speaker.next();
    }
    (late, most)
}

#[test]
fn a_slow_senders_clock_doesnt_make_them_choppy() {
    // A sound card 50 ppm slow takes 90 ms in 30 minutes; 2000 ppm
    // takes as much in 45 s.
    let (late, _) = talk_without_a_pause(2000.0, 15, 120);
    assert!(late < 10, "{late} packets came too late to play");
}

#[test]
fn a_fast_senders_clock_doesnt_build_up_delay() {
    let (_, most) = talk_without_a_pause(-2000.0, 15, 120);
    assert!(most <= START + 2, "{most} packets waited");
}
