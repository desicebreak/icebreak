mod offers;
mod stall;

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
