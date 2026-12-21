//! Live: a stereo microphone on the pure-Rust engine reaches another Rust
//! engine in two channels, each its own; and an encrypted microphone's
//! verdicts follow the keys on both sides.
//!
//! Needs the local stack (`scripts/test-stack up`), then:
//!
//! ```sh
//! cargo test --profile fast -p icebreak-livekit --test live_stereo -- --ignored --nocapture
//! ```
//!
//! One room publishes stereo Opus, 440 Hz on the left and 550 Hz on the
//! right; the other must decode two channels, with each tone in its own.
//! libwebrtc's own subscribers decode mono, as their answers don't ask for
//! stereo, so the receiver here is Rust too. `ICEBREAK_LIVEKIT_URL`,
//! `_KEY` and `_SECRET` point it at another server.
//!
//! The encrypted speaker starts without its own key, so sends nothing,
//! then gets one; the listener, listening, starts without the speaker's,
//! then gets a wrong one, then the right one. Each step must report as libwebrtc's
//! frame cryptor would: `MissingKey`, `Ok`, `MissingKey`,
//! `DecryptionFailed`, `Ok`.

use std::sync::Arc;
use std::time::Duration;

use icebreak_livekit::{
    ConnectOptions, EncryptionState, KeyRing, Room, RoomEvent, RoomEvents, TrackSource,
};
use livekit_api::access_token::{AccessToken, VideoGrants};
use livekit_api::services::room::{CreateRoomOptions, RoomClient};
use tokio::sync::broadcast;
use tokio::time::timeout;

const RATE: u32 = 48_000;
/// 10 ms at 48 kHz, as capture hands it over.
const CHUNK: usize = 480;
const LEFT: f32 = 440.0;
const RIGHT: f32 = 550.0;
/// Two seconds of 20 ms frames.
const FRAMES: usize = 100;

fn setting(name: &str, default: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| default.to_owned())
}

fn key() -> String {
    setting("ICEBREAK_LIVEKIT_KEY", "icebreak-test")
}

fn secret() -> String {
    setting(
        "ICEBREAK_LIVEKIT_SECRET",
        "icebreak-test-secret-do-not-deploy",
    )
}

fn token(room: &str, identity: &str) -> String {
    AccessToken::with_api_key(&key(), &secret())
        .with_identity(identity)
        .with_grants(VideoGrants {
            room_join: true,
            room: room.to_owned(),
            ..Default::default()
        })
        .to_jwt()
        .expect("a token")
}

/// 10 ms of `left` and `right`, interleaved, continuing from sample `start`.
fn stereo_tone(start: u64) -> Vec<i16> {
    (0..CHUNK as u64)
        .flat_map(|i| {
            let t = (start + i) as f32 / RATE as f32;
            [LEFT, RIGHT]
                .map(|frequency| ((t * frequency * std::f32::consts::TAU).sin() * 10_000.0) as i16)
        })
        .collect()
}

/// The power of `frequency` in `samples` (Goertzel).
fn power(samples: &[i16], frequency: f32) -> f64 {
    let coefficient = 2.0 * (std::f64::consts::TAU * f64::from(frequency) / f64::from(RATE)).cos();
    let (mut previous, mut before) = (0.0, 0.0);
    for &sample in samples {
        let current = f64::from(sample) + coefficient * previous - before;
        before = previous;
        previous = current;
    }
    (previous * previous + before * before - coefficient * previous * before) / samples.len() as f64
}

/// Asserts one channel carries `expected` and not `other`.
fn assert_channel(which: &str, samples: &[i16], expected: f32, other: f32) {
    let wanted = power(samples, expected);
    let unwanted = power(samples, other);
    println!("{which}: {expected} Hz power {wanted:.3e}, {other} Hz power {unwanted:.3e}");
    assert!(wanted > 1e5, "the {which} channel is silent");
    assert!(
        wanted > unwanted * 20.0,
        "the {which} channel doesn't carry its own tone alone"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs a LiveKit server: scripts/test-stack up"]
async fn stereo_reaches_a_rust_subscriber_in_two_channels() {
    let url = setting("ICEBREAK_LIVEKIT_URL", "ws://localhost:17880");
    let room = format!("rust-webrtc-{}-stereo", std::process::id());
    RoomClient::with_api_key(&url.replacen("ws", "http", 1), &key(), &secret())
        .create_room(&room, CreateRoomOptions::default())
        .await
        .expect("the test room");

    let (speaker, _speaker_events) =
        Room::connect(&url, &token(&room, "speaker"), ConnectOptions::default())
            .await
            .expect("the speaker joins");
    let microphone = speaker
        .publish_audio("microphone", TrackSource::Microphone, false, true)
        .await
        .expect("the speaker publishes");
    let sender = tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_millis(10));
        for chunk in 0u64.. {
            tick.tick().await;
            if microphone
                .capture(&stereo_tone(chunk * CHUNK as u64), RATE, 2)
                .await
                .is_err()
            {
                break;
            }
        }
    });

    let (listener, mut events) =
        Room::connect(&url, &token(&room, "listener"), ConnectOptions::default())
            .await
            .expect("the listener joins");
    let heard = timeout(Duration::from_secs(30), async {
        let track = loop {
            match events.recv().await.expect("room events") {
                RoomEvent::TrackSubscribed { track } => break track,
                other => println!("listener: {other:?}"),
            }
        };
        let mut frames = track.frames();
        // Past the start, while the jitter buffer fills.
        let mut heard = Vec::new();
        let mut seen = 0;
        while heard.len() < FRAMES {
            match frames.recv().await {
                Ok(frame) => {
                    assert_eq!(frame.channels, 2, "a stereo track decodes in two channels");
                    seen += 1;
                    if seen > 25 {
                        heard.push(frame.samples);
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => {}
                Err(error) => panic!("decoded frames: {error}"),
            }
        }
        heard
    })
    .await
    .expect("the listener hears the speaker within 30 s");

    let samples: Vec<i16> = heard
        .iter()
        .flat_map(|frame| frame.iter().copied())
        .collect();
    let left: Vec<i16> = samples.iter().step_by(2).copied().collect();
    let right: Vec<i16> = samples.iter().skip(1).step_by(2).copied().collect();
    assert_channel("left", &left, LEFT, RIGHT);
    assert_channel("right", &right, RIGHT, LEFT);

    sender.abort();
    listener.close().await;
    speaker.close().await;
}

/// The next verdict on `identity`'s frames.
async fn verdict(events: &mut RoomEvents, identity: &str) -> EncryptionState {
    timeout(Duration::from_secs(10), async {
        loop {
            match events.recv().await.expect("room events") {
                RoomEvent::EncryptionState {
                    identity: about,
                    state,
                } if about == identity => break state,
                other => println!("{other:?}"),
            }
        }
    })
    .await
    .expect("a verdict within 10 s")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs a LiveKit server: scripts/test-stack up"]
async fn encryption_verdicts_follow_the_keys() {
    let url = setting("ICEBREAK_LIVEKIT_URL", "ws://localhost:17880");
    let room = format!("rust-webrtc-{}-verdicts", std::process::id());
    RoomClient::with_api_key(&url.replacen("ws", "http", 1), &key(), &secret())
        .create_room(&room, CreateRoomOptions::default())
        .await
        .expect("the test room");
    let encrypted = |keys: &Arc<KeyRing>| ConnectOptions {
        encryption: Some(Arc::clone(keys)),
        ..ConnectOptions::default()
    };

    let speaker_keys = Arc::new(KeyRing::default());
    let (speaker, mut speaker_events) =
        Room::connect(&url, &token(&room, "speaker"), encrypted(&speaker_keys))
            .await
            .expect("the speaker joins");
    let microphone = speaker
        .publish_audio("microphone", TrackSource::Microphone, false, false)
        .await
        .expect("the speaker publishes");
    let sender = tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_millis(10));
        for chunk in 0u64.. {
            tick.tick().await;
            let tone: Vec<i16> = stereo_tone(chunk * CHUNK as u64)
                .into_iter()
                .step_by(2)
                .collect();
            if microphone.capture(&tone, RATE, 1).await.is_err() {
                break;
            }
        }
    });
    assert_eq!(
        verdict(&mut speaker_events, "speaker").await,
        EncryptionState::MissingKey,
        "without its own key the speaker sends nothing"
    );
    speaker_keys.set_key("speaker", 0, b"the speaker's key");
    assert_eq!(
        verdict(&mut speaker_events, "speaker").await,
        EncryptionState::Ok
    );

    let listener_keys = Arc::new(KeyRing::default());
    let (listener, mut events) =
        Room::connect(&url, &token(&room, "listener"), encrypted(&listener_keys))
            .await
            .expect("the listener joins");
    // A track decrypts what it receives while someone listens.
    let track = timeout(Duration::from_secs(10), async {
        loop {
            if let RoomEvent::TrackSubscribed { track } = events.recv().await.expect("room events")
            {
                break track;
            }
        }
    })
    .await
    .expect("the listener subscribes");
    let _frames = track.frames();
    assert_eq!(
        verdict(&mut events, "speaker").await,
        EncryptionState::MissingKey
    );
    listener_keys.set_key("speaker", 0, b"not the speaker's key");
    assert_eq!(
        verdict(&mut events, "speaker").await,
        EncryptionState::DecryptionFailed
    );
    listener_keys.set_key("speaker", 0, b"the speaker's key");
    assert_eq!(verdict(&mut events, "speaker").await, EncryptionState::Ok);

    sender.abort();
    listener.close().await;
    speaker.close().await;
}
