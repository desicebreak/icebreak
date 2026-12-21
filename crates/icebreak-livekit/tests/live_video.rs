//! Live: the pure-Rust engine receives a camera that libwebrtc publishes, as
//! whole H264 frames, in the clear and under LiveKit's frame encryption.
//!
//! Needs the local stack (`scripts/test-stack up`), then:
//!
//! ```sh
//! cargo test --profile fast -p icebreak-livekit --test live_video -- --ignored --nocapture
//! ```
//!
//! libwebrtc publishes a moving 1280×720 picture in H264 with three
//! simulcast layers. The Rust side must get a keyframe first, starting with
//! its parameter sets, and frames after it; a listener joining later must
//! get a keyframe within a second, which it asks for; and asking for the
//! track at 320×180 must bring the smallest layer, a fraction of the bytes.
//! A screen share, one layer, must stop when unsubscribed and come again
//! when subscribed. `ICEBREAK_LIVEKIT_URL`, `_KEY` and `_SECRET` point it at another server.

use std::sync::Arc;
use std::time::Duration;

use icebreak_livekit::{
    ConnectOptions, EncodedFrame, KeyRing, RemoteVideoTrack, Room as RustRoom, RoomEvent,
    RoomEvents, VideoCodec,
};
use livekit::e2ee::key_provider::{KeyDerivationAlgorithm, KeyProvider, KeyProviderOptions};
use livekit::e2ee::{E2eeOptions, EncryptionType};
use livekit::options::{TrackPublishOptions, VideoCodec as LkCodec};
use livekit::track::{LocalTrack, LocalVideoTrack, TrackSource};
use livekit::webrtc::video_frame::{I420Buffer, VideoFrame, VideoRotation};
use livekit::webrtc::video_source::native::NativeVideoSource;
use livekit::webrtc::video_source::{RtcVideoSource, VideoResolution};
use livekit::{Room as LkRoom, RoomOptions};
use livekit_api::access_token::{AccessToken, VideoGrants};
use livekit_api::services::room::{CreateRoomOptions, RoomClient};
use tokio::sync::broadcast;
use tokio::time::{Instant, timeout};

const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;
const SHARED_KEY: &[u8] = b"icebreak live video shared key";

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

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs a LiveKit server: scripts/test-stack up"]
async fn rust_engine_receives_libwebrtc_h264() {
    receives("clear", false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs a LiveKit server: scripts/test-stack up"]
async fn rust_engine_receives_libwebrtc_h264_encrypted() {
    receives("encrypted", true).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs a LiveKit server: scripts/test-stack up"]
async fn rust_engine_unsubscribes_and_subscribes_a_screen_share() {
    let (url, room) = room("share").await;
    let (sharer, filming) = film(&url, &room, false, TrackSource::Screenshare).await;
    let (watcher, mut events) =
        RustRoom::connect(&url, &token(&room, "watcher"), ConnectOptions::default())
            .await
            .expect("the Rust engine joins");
    let track = subscribed(&mut events).await;
    // The best it has: the one layer.
    track.set_view(Some((0, 0))).await;
    let mut frames = track.frames();
    assert!(next(&mut frames, Duration::from_secs(10)).await.keyframe);
    bytes_per_second(&mut frames).await;
    println!("watching the share");

    watcher.set_subscribed(track.sid(), false).await;
    timeout(Duration::from_secs(10), async {
        loop {
            match events.recv().await.expect("room events") {
                RoomEvent::TrackUnsubscribed { sid, .. } if sid == track.sid() => break,
                other => println!("watcher: {other:?}"),
            }
        }
    })
    .await
    .expect("the share is unsubscribed");
    // Its frames end.
    timeout(Duration::from_secs(5), async {
        while !matches!(
            frames.recv().await,
            Err(broadcast::error::RecvError::Closed)
        ) {}
    })
    .await
    .expect("the share's frames end");

    let started = Instant::now();
    watcher.set_subscribed(track.sid(), true).await;
    let again = subscribed(&mut events).await;
    assert_eq!(again.sid(), track.sid());
    again.set_view(Some((0, 0))).await;
    let mut frames = again.frames();
    assert!(next(&mut frames, Duration::from_secs(10)).await.keyframe);
    println!(
        "subscribed again: first frame after {:?}",
        started.elapsed()
    );
    bytes_per_second(&mut frames).await;

    filming.abort();
    watcher.close().await;
    let _ = sharer.close().await;
}

/// A new room on the server at `ICEBREAK_LIVEKIT_URL`, and that URL.
async fn room(name: &str) -> (String, String) {
    let url = setting("ICEBREAK_LIVEKIT_URL", "ws://localhost:17880");
    let room = format!("rust-webrtc-{}-video-{name}", std::process::id());
    RoomClient::with_api_key(&url.replacen("ws", "http", 1), &key(), &secret())
        .create_room(&room, CreateRoomOptions::default())
        .await
        .expect("the test room");
    (url, room)
}

/// The next video track subscribed.
async fn subscribed(events: &mut RoomEvents) -> RemoteVideoTrack {
    timeout(Duration::from_secs(20), async {
        loop {
            match events.recv().await.expect("room events") {
                RoomEvent::VideoSubscribed { track } => break track,
                other => println!("watcher: {other:?}"),
            }
        }
    })
    .await
    .expect("the video is subscribed")
}

/// libwebrtc joins `room` and publishes a moving picture as `kind` in
/// H264: a camera in three simulcast layers, a screen in one.
async fn film(
    url: &str,
    room: &str,
    encrypted: bool,
    kind: TrackSource,
) -> (LkRoom, tokio::task::JoinHandle<()>) {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .try_init();
    let mut lk_options = RoomOptions::default();
    // As Matrix calls publish: the server pauses layers no one watches. Not
    // for one layer: this SDK announces it as low but takes it for high,
    // and turns it off when the server asks for low only.
    lk_options.dynacast = kind == TrackSource::Camera;
    if encrypted {
        let key_options = KeyProviderOptions {
            key_derivation_algorithm: KeyDerivationAlgorithm::HKDF,
            ..Default::default()
        };
        lk_options.encryption = Some(E2eeOptions {
            encryption_type: EncryptionType::Gcm,
            key_provider: KeyProvider::with_shared_key(key_options, SHARED_KEY.to_vec()),
        });
    }
    let (camera, _camera_events) = LkRoom::connect(url, &token(room, "camera"), lk_options)
        .await
        .expect("libwebrtc joins");
    let source = NativeVideoSource::new(
        VideoResolution {
            width: WIDTH,
            height: HEIGHT,
        },
        false,
    );
    let track =
        LocalVideoTrack::create_video_track("camera", RtcVideoSource::Native(source.clone()));
    camera
        .local_participant()
        .publish_track(
            LocalTrack::Video(track),
            TrackPublishOptions {
                source: kind,
                video_codec: LkCodec::H264,
                simulcast: kind == TrackSource::Camera,
                ..Default::default()
            },
        )
        .await
        .expect("libwebrtc publishes its video");
    let filming = tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_millis(33));
        for count in 0..u32::MAX {
            tick.tick().await;
            source.capture_frame(&VideoFrame {
                rotation: VideoRotation::VideoRotation0,
                timestamp_us: i64::from(count) * 33_333,
                frame_metadata: None,
                buffer: picture(count),
            });
        }
    });
    (camera, filming)
}

async fn receives(name: &str, encrypted: bool) {
    let (url, room) = room(name).await;
    let (camera, filming) = film(&url, &room, encrypted, TrackSource::Camera).await;

    // The Rust engine watches.
    let keys = encrypted.then(|| {
        let keys = KeyRing::default();
        keys.set_shared_key(0, SHARED_KEY);
        Arc::new(keys)
    });
    let options = ConnectOptions {
        encryption: keys,
        ..ConnectOptions::default()
    };
    let (watcher, mut events) = RustRoom::connect(&url, &token(&room, "watcher"), options)
        .await
        .expect("the Rust engine joins");
    let track = subscribed(&mut events).await;

    let mut frames = track.frames();
    let first = next(&mut frames, Duration::from_secs(10)).await;
    assert_eq!(first.codec, VideoCodec::H264);
    assert!(first.keyframe, "the first frame is a keyframe");
    let types = nal_types(&first.data);
    println!(
        "first frame: {} bytes, NAL units {types:?}",
        first.data.len()
    );
    assert!(
        types.starts_with(&[7, 8]),
        "a keyframe starts with SPS and PPS"
    );
    assert!(types.contains(&5), "a keyframe has an IDR slice");
    let full = bytes_per_second(&mut frames).await;

    // A listener joining later gets a keyframe soon, which it asks for.
    let started = Instant::now();
    let mut late = track.frames();
    loop {
        if next(&mut late, Duration::from_secs(2)).await.keyframe {
            break;
        }
    }
    println!("a late listener's keyframe came in {:?}", started.elapsed());
    assert!(started.elapsed() < Duration::from_secs(1));
    drop(late);

    // The smallest layer, for a small tile.
    small_layer(&track, &mut frames, full).await;

    filming.abort();
    watcher.close().await;
    let _ = camera.close().await;
}

async fn small_layer(
    track: &RemoteVideoTrack,
    frames: &mut broadcast::Receiver<EncodedFrame>,
    full: u64,
) {
    track.set_view(Some((320, 180))).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    *frames = frames.resubscribe();
    let small = bytes_per_second(frames).await;
    println!("full view {full} B/s, 320×180 {small} B/s");
    assert!(
        small * 3 < full,
        "the small view didn't get a smaller layer"
    );
}

/// The next frame, skipping any the listener lagged past.
async fn next(frames: &mut broadcast::Receiver<EncodedFrame>, within: Duration) -> EncodedFrame {
    timeout(within, async {
        loop {
            match frames.recv().await {
                Ok(frame) => break frame,
                Err(broadcast::error::RecvError::Lagged(_)) => {}
                Err(error) => panic!("frames: {error}"),
            }
        }
    })
    .await
    .expect("a frame in time")
}

/// Bytes a second over two seconds of frames, which must keep coming.
async fn bytes_per_second(frames: &mut broadcast::Receiver<EncodedFrame>) -> u64 {
    let started = Instant::now();
    let (mut bytes, mut count) = (0, 0);
    while started.elapsed() < Duration::from_secs(2) {
        bytes += next(frames, Duration::from_secs(2)).await.data.len() as u64;
        count += 1;
    }
    println!("{count} frames in 2 s");
    assert!(count > 20, "frames stopped coming");
    bytes / 2
}

/// The NAL unit types of an Annex B frame.
fn nal_types(frame: &[u8]) -> Vec<u8> {
    frame
        .windows(4)
        .filter(|window| window[..3] == [0, 0, 1])
        .map(|window| window[3] & 0x1F)
        .collect()
}

/// A picture that moves, so every frame has something to encode.
fn picture(count: u32) -> I420Buffer {
    let mut buffer = I420Buffer::new(WIDTH, HEIGHT);
    let (stride_y, _, _) = buffer.strides();
    let (y, u, v) = buffer.data_mut();
    for (row, line) in y.chunks_mut(stride_y as usize).enumerate() {
        for (column, pixel) in line.iter_mut().enumerate() {
            *pixel = ((column as u32 + row as u32 + count * 8) % 256) as u8;
        }
    }
    u.fill(90);
    v.fill(160);
    buffer
}
