//! Live: the pure-Rust engine sends video encoded as the program encodes
//! its camera (`voice::rust_simulcast`, `icebreak_media::encode`), through
//! the transport's publication, to another Rust engine and to libwebrtc,
//! in the clear and under LiveKit's frame encryption.
//!
//! Needs the local stack (`scripts/test-stack up`), then:
//!
//! ```sh
//! cargo test --profile fast -p icebreak-matrix \
//!   send_tests -- --ignored --nocapture --test-threads 1
//! ```
//!
//! A camera goes in three simulcast layers, 1280×720, 640×360 and 320×180;
//! a screen share in one. The Rust viewer must decode a whole picture of
//! the size it asked for, the first frame a keyframe; a listener joining
//! later must get a keyframe within a second, which only a keyframe request
//! brings, as the encoder makes one every three seconds by itself; and
//! libwebrtc must show pictures of the full size.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use icebreak_discord_voice_net::rtp::Codec;
use icebreak_livekit::{
    ConnectOptions, EncodedFrame, KeyRing, RemoteVideoTrack, Room, RoomEvent, RoomEvents,
};
use icebreak_media::decode::Decoder;
use icebreak_model::picture::I420;
use livekit::e2ee::key_provider::{KeyDerivationAlgorithm, KeyProvider, KeyProviderOptions};
use livekit::e2ee::{E2eeOptions, EncryptionType};
use livekit::webrtc::video_stream::native::NativeVideoStream;
use livekit::{Room as LkRoom, RoomEvent as LkEvent, RoomOptions};
use livekit_api::access_token::{AccessToken, VideoGrants};
use livekit_api::services::room::{CreateRoomOptions, RoomClient};
use matrix_rtc_media::{MediaStreamKind, PublishOptions, VideoSourceConfig};
use tokio::sync::broadcast;
use tokio::time::timeout;

use super::sending;
use super::video::{VideoLayer, VideoSources};
use crate::voice::rust_simulcast::{Layered, Simulcast, camera_layers};

pub(super) const URL: &str = "ws://localhost:17880";
pub(super) const KEY: &str = "icebreak-test";
pub(super) const SECRET: &str = "icebreak-test-secret-do-not-deploy";
const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;
const SHARED_KEY: &[u8] = b"icebreak live sending shared key";

pub(super) fn token(room: &str, identity: &str) -> String {
    AccessToken::with_api_key(KEY, SECRET)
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
#[ignore = "needs the local stack: scripts/test-stack up"]
async fn rust_engine_sends_a_camera() {
    sends("camera", MediaStreamKind::Camera, false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the local stack: scripts/test-stack up"]
async fn rust_engine_sends_a_camera_encrypted() {
    sends("camera-e2ee", MediaStreamKind::Camera, true).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the local stack: scripts/test-stack up"]
async fn rust_engine_sends_a_screen_share() {
    sends("share", MediaStreamKind::ScreenShare, false).await;
}

async fn sends(name: &str, kind: MediaStreamKind, encrypted: bool) {
    crate::test_support::logging();
    let room = format!("rust-webrtc-{}-sending-{name}", std::process::id());
    RoomClient::with_api_key(&URL.replacen("ws", "http", 1), KEY, SECRET)
        .create_room(&room, CreateRoomOptions::default())
        .await
        .expect("the test room");
    let options = || ConnectOptions {
        encryption: encrypted.then(|| {
            let keys = KeyRing::default();
            keys.set_shared_key(0, SHARED_KEY);
            Arc::new(keys)
        }),
        ..ConnectOptions::default()
    };
    let (sender, _sender_events) = Room::connect(URL, &token(&room, "sender"), options())
        .await
        .expect("the sender joins");
    let layers = match kind {
        MediaStreamKind::Camera => camera_layers(WIDTH, HEIGHT),
        _ => vec![VideoLayer {
            width: WIDTH,
            height: HEIGHT,
            max_bitrate: 2_000_000,
        }],
    };
    let source = Layered::new(layers);
    let sources = VideoSources::default();
    sources.set(kind, source.clone());
    let config = VideoSourceConfig {
        width: WIDTH,
        height: HEIGHT,
    };
    let publish = match kind {
        MediaStreamKind::Camera => PublishOptions::camera(config),
        _ => PublishOptions::screen_share(config),
    };
    let published = Instant::now();
    let track = sending::publish(&sender, &sources, &publish)
        .await
        .expect("the video is published");
    let filming = film(source);
    let at_published = published.elapsed();

    let (viewer, mut events) = Room::connect(URL, &token(&room, "viewer"), options())
        .await
        .expect("the Rust viewer joins");
    let at_joined = published.elapsed();
    let remote = subscribed(&mut events).await;
    let at_subscribed = published.elapsed();
    remote.set_view(Some((0, 0))).await;
    let mut frames = remote.frames();
    let first = next(&mut frames, Duration::from_secs(10)).await;
    let at_first = published.elapsed();
    assert!(first.keyframe, "the first frame is a keyframe");
    // The server may start on a smaller layer whose keyframe came first,
    // and move up on the next of the full one.
    let mut keyframe = first.clone();
    while picture_size(&keyframe, &mut frames).await != (WIDTH, HEIGHT) {
        keyframe = loop {
            let frame = next(&mut frames, Duration::from_secs(5)).await;
            if frame.keyframe {
                break frame;
            }
        };
    }
    println!(
        "{name}: first frame {at_first:?} after publishing, {} bytes, the full picture at {:?}: \
         published at {at_published:?}, the viewer joined at {at_joined:?} and was subscribed \
         at {at_subscribed:?}",
        first.data.len(),
        published.elapsed(),
    );
    let full = bytes_per_second(&mut frames).await;

    // A listener joining later gets a keyframe soon, which it asks for.
    let started = Instant::now();
    let mut late = remote.frames();
    while !next(&mut late, Duration::from_secs(2)).await.keyframe {}
    println!(
        "{name}: a late listener's keyframe came in {:?}",
        started.elapsed()
    );
    assert!(started.elapsed() < Duration::from_secs(1));
    drop(late);

    if kind == MediaStreamKind::Camera {
        remote.set_view(Some((320, 180))).await;
        tokio::time::sleep(Duration::from_secs(2)).await;
        let mut small = remote.frames();
        let first = loop {
            let frame = next(&mut small, Duration::from_secs(5)).await;
            if frame.keyframe {
                break frame;
            }
            remote.request_keyframe();
        };
        assert_eq!(picture_size(&first, &mut small).await, (320, 180));
        let small = bytes_per_second(&mut small).await;
        println!("{name}: full view {full} B/s, 320×180 {small} B/s");
        assert!(
            small * 3 < full,
            "the small view didn't get a smaller layer"
        );
    }
    viewer.close().await;

    libwebrtc_watches(&room, encrypted).await;

    track.unpublish().await.expect("the video is unpublished");
    filming.store(true, Ordering::Relaxed);
    sender.close().await;
}

/// libwebrtc joins and shows the video at its full size.
async fn libwebrtc_watches(room: &str, encrypted: bool) {
    let mut options = RoomOptions::default();
    if encrypted {
        let key_options = KeyProviderOptions {
            key_derivation_algorithm: KeyDerivationAlgorithm::HKDF,
            ..Default::default()
        };
        options.encryption = Some(E2eeOptions {
            encryption_type: EncryptionType::Gcm,
            key_provider: KeyProvider::with_shared_key(key_options, SHARED_KEY.to_vec()),
        });
    }
    let started = Instant::now();
    let (viewer, mut events) = LkRoom::connect(URL, &token(room, "libwebrtc"), options)
        .await
        .expect("libwebrtc joins");
    let track = timeout(Duration::from_secs(20), async {
        loop {
            match events.recv().await.expect("libwebrtc's events") {
                LkEvent::TrackSubscribed {
                    track: livekit::track::RemoteTrack::Video(track),
                    ..
                } => break track,
                other => tracing::debug!(?other, "libwebrtc"),
            }
        }
    })
    .await
    .expect("libwebrtc subscribes");
    let mut stream = NativeVideoStream::new(track.rtc_track());
    let size = timeout(Duration::from_secs(10), async {
        let mut first = true;
        loop {
            let frame = stream.next().await.expect("libwebrtc's frames");
            let size = (frame.buffer.width(), frame.buffer.height());
            if std::mem::take(&mut first) {
                println!(
                    "libwebrtc: first picture {size:?} after {:?}",
                    started.elapsed()
                );
            }
            if size == (WIDTH, HEIGHT) {
                break size;
            }
        }
    })
    .await
    .expect("libwebrtc shows the full picture");
    let mut count = 0;
    let counting = Instant::now();
    while counting.elapsed() < Duration::from_secs(2) {
        timeout(Duration::from_secs(2), stream.next())
            .await
            .expect("libwebrtc's frames keep coming")
            .expect("libwebrtc's frames");
        count += 1;
    }
    println!(
        "libwebrtc: {size:?} after {:?}, {count} pictures in 2 s",
        started.elapsed()
    );
    assert!(count > 20, "libwebrtc's pictures stopped");
    let _ = viewer.close().await;
}

/// Films a moving picture into `source` at 30 frames a second, on a thread
/// as a camera's, until the flag returned is set.
pub(super) fn film(source: Arc<Layered>) -> Arc<AtomicBool> {
    let stop = Arc::new(AtomicBool::new(false));
    let stopping = Arc::clone(&stop);
    std::thread::spawn(move || {
        let mut simulcast = Simulcast::new(source, 30, Instant::now());
        let (width, height) = (WIDTH as usize, HEIGHT as usize);
        let mut y = vec![0u8; width * height];
        let (u, v) = (
            vec![90u8; width * height / 4],
            vec![160u8; width * height / 4],
        );
        let mut count = 0usize;
        while !stopping.load(Ordering::Relaxed) {
            for (row, line) in y.chunks_mut(width).enumerate() {
                for (column, pixel) in line.iter_mut().enumerate() {
                    *pixel = ((column + row + count * 8) % 256) as u8;
                }
            }
            simulcast.encode(&I420 {
                width: WIDTH,
                height: HEIGHT,
                y: &y,
                u: &u,
                v: &v,
                strides: [WIDTH, WIDTH / 2, WIDTH / 2],
            });
            count += 1;
            std::thread::sleep(Duration::from_millis(33));
        }
    });
    stop
}

/// The next video track subscribed.
pub(super) async fn subscribed(events: &mut RoomEvents) -> RemoteVideoTrack {
    timeout(Duration::from_secs(20), async {
        loop {
            match events.recv().await.expect("room events") {
                RoomEvent::VideoSubscribed { track } => break track,
                other => tracing::debug!(?other, "viewer"),
            }
        }
    })
    .await
    .expect("the video is subscribed")
}

/// The size of the picture decoding from `keyframe` on gives.
pub(super) async fn picture_size(
    keyframe: &EncodedFrame,
    frames: &mut broadcast::Receiver<EncodedFrame>,
) -> (u32, u32) {
    let mut decoder = Decoder::with_threads(Codec::H264, 1).expect("an H264 decoder");
    let mut frame = keyframe.clone();
    loop {
        if let Some(picture) = decoder.decode(&frame.data).expect("the frame decodes") {
            let picture = picture.i420();
            return (picture.width, picture.height);
        }
        frame = next(frames, Duration::from_secs(2)).await;
    }
}

/// The next frame, skipping any the listener lagged past.
pub(super) async fn next(
    frames: &mut broadcast::Receiver<EncodedFrame>,
    within: Duration,
) -> EncodedFrame {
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
