//! Live: the program's camera through the transport, as it goes on: a
//! camera of another size is published anew with layers of its own, and a
//! camera comes back after its room rejoins.
//!
//! Needs the local stack (`scripts/test-stack up`), then:
//!
//! ```sh
//! cargo test --profile fast -p icebreak-matrix --features matrix-rust-webrtc \
//!   camera_tests -- --ignored --nocapture --test-threads 1
//! ```

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Result;
use icebreak_livekit::{ConnectOptions, KeyRing, RemoteVideoTrack, Room, RoomEvent, RoomEvents};
use icebreak_model::picture::I420;
use livekit_api::services::room::{CreateRoomOptions, RoomClient};
use matrix_rtc_media::{LocalTrackHandle, MediaStreamKind, PublishOptions, VideoSourceConfig};
use tokio::time::timeout;

use super::send_tests::{KEY, SECRET, URL, film, next, picture_size, subscribed, token};
use super::sending;
use super::video::VideoSources;
use crate::voice::rust_filming::{Filming, Publishes};
use crate::voice::rust_simulcast::{Layered, camera_layers};

/// Publishes into a test's room, as the call does into its own.
struct Publisher<'a> {
    room: &'a Room,
    sources: VideoSources,
}

impl Publishes for Publisher<'_> {
    async fn publish_track(&self, options: PublishOptions) -> Result<Arc<dyn LocalTrackHandle>> {
        Ok(sending::publish(self.room, &self.sources, &options).await?)
    }
}

async fn room(name: &str) -> String {
    let room = format!("rust-webrtc-{}-{name}", std::process::id());
    RoomClient::with_api_key(&URL.replacen("ws", "http", 1), KEY, SECRET)
        .create_room(&room, CreateRoomOptions::default())
        .await
        .expect("the test room");
    room
}

/// Waits until `remote`, viewed at `view`, decodes pictures of `size`. The
/// server may forward a smaller layer first, as with a new track, and
/// switches at the next keyframe of the one it wants.
async fn shows(remote: &RemoteVideoTrack, view: (u32, u32), size: (u32, u32)) {
    remote.set_view(Some(view)).await;
    let mut frames = remote.frames();
    let mut seen = Vec::new();
    let found = timeout(Duration::from_secs(10), async {
        loop {
            let frame = next(&mut frames, Duration::from_secs(5)).await;
            if !frame.keyframe {
                remote.request_keyframe();
                continue;
            }
            let decoded = picture_size(&frame, &mut frames).await;
            if decoded == size {
                break;
            }
            seen.push(decoded);
        }
    })
    .await;
    assert!(found.is_ok(), "no {size:?} picture, only {seen:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the local stack: scripts/test-stack up"]
async fn a_camera_of_another_size_is_published_anew() {
    crate::test_support::logging();
    let room = room("resized").await;
    let options = ConnectOptions::default;
    let (sender, _sender_events) = Room::connect(URL, &token(&room, "sender"), options())
        .await
        .expect("the sender joins");
    let (viewer, mut events) = Room::connect(URL, &token(&room, "viewer"), options())
        .await
        .expect("the viewer joins");
    let sources = VideoSources::default();
    let publisher = Publisher {
        room: &sender,
        sources: sources.clone(),
    };
    let mut filming = Filming::new(&sources);
    let size = Arc::new(Mutex::new((640, 360)));
    let stop = camera(filming.sink(), Arc::clone(&size));
    tokio::time::sleep(Duration::from_millis(300)).await;

    filming.send(&publisher).await.expect("the camera is sent");
    let first = subscribed(&mut events).await;
    shows(&first, (0, 0), (640, 360)).await;
    println!("a 640×360 camera shows at 640×360");

    // Another camera, larger: the same track can't take its layers.
    *size.lock().unwrap() = (1280, 720);
    tokio::time::sleep(Duration::from_millis(300)).await;
    let resized = Instant::now();
    filming
        .send(&publisher)
        .await
        .expect("the camera is sent anew");
    let second = subscribed(&mut events).await;
    assert_ne!(second.sid(), first.sid(), "a new track");
    shows(&second, (0, 0), (1280, 720)).await;
    println!(
        "the 1280×720 camera shows {:?} after the change",
        resized.elapsed()
    );
    // Its three layers: the smallest serves a small view.
    shows(&second, (320, 180), (320, 180)).await;

    stop.store(true, Ordering::Relaxed);
    filming.stop().await;
    viewer.close().await;
    sender.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the local stack: scripts/test-stack up"]
async fn a_camera_comes_back_after_rejoining() {
    crate::test_support::logging();
    let room = room("rejoined").await;
    let options = || ConnectOptions {
        encryption: Some({
            let keys = KeyRing::default();
            keys.set_shared_key(0, b"icebreak live rejoin shared key");
            Arc::new(keys)
        }),
        ..ConnectOptions::default()
    };
    let (sender, mut sender_events) = Room::connect(URL, &token(&room, "sender"), options())
        .await
        .expect("the sender joins");
    let source = Layered::new(camera_layers(1280, 720));
    let sources = VideoSources::default();
    sources.set(MediaStreamKind::Camera, source.clone());
    let config = VideoSourceConfig {
        width: 1280,
        height: 720,
    };
    let track = sending::publish(&sender, &sources, &PublishOptions::camera(config))
        .await
        .expect("the camera is published");
    let filming = film(source);
    let (viewer, mut events) = Room::connect(URL, &token(&room, "viewer"), options())
        .await
        .expect("the viewer joins");
    let before = subscribed(&mut events).await;
    shows(&before, (0, 0), (1280, 720)).await;

    let lost = Instant::now();
    sender.simulate_session_loss().await;
    rejoined(&mut sender_events).await;
    println!("the sender rejoined in {:?}", lost.elapsed());
    let after = subscribed(&mut events).await;
    assert_ne!(after.sid(), before.sid(), "the camera is published anew");
    shows(&after, (0, 0), (1280, 720)).await;
    println!("the camera shows again {:?} after the loss", lost.elapsed());

    track.unpublish().await.expect("the camera is unpublished");
    filming.store(true, Ordering::Relaxed);
    viewer.close().await;
    sender.close().await;
}

/// Waits for the room to have joined again.
async fn rejoined(events: &mut RoomEvents) {
    timeout(Duration::from_secs(60), async {
        loop {
            match events.recv().await.expect("the sender's events") {
                RoomEvent::Reconnected => break,
                RoomEvent::Disconnected { reason } => panic!("the room ended: {reason}"),
                other => tracing::debug!(?other, "sender"),
            }
        }
    })
    .await
    .expect("the sender rejoins within 60 s");
}

/// Films moving stripes at `size`, which the test changes, 30 frames a
/// second into `sink`, as a camera's thread does, until the flag is set.
fn camera(mut sink: icebreak_media::camera::Sink, size: Arc<Mutex<(u32, u32)>>) -> Arc<AtomicBool> {
    let stop = Arc::new(AtomicBool::new(false));
    let stopping = Arc::clone(&stop);
    std::thread::spawn(move || {
        let mut count = 0usize;
        let mut planes = Vec::new();
        while !stopping.load(Ordering::Relaxed) {
            let (width, height) = *size.lock().unwrap();
            let (luma, chroma) = ((width * height) as usize, (width * height / 4) as usize);
            planes.resize(luma + 2 * chroma, 128);
            let (y, uv) = planes.split_at_mut(luma);
            for (at, pixel) in y.iter_mut().enumerate() {
                *pixel = ((at % width as usize + count * 8) % 256) as u8;
            }
            let (u, v) = uv.split_at(chroma);
            sink(&I420 {
                width,
                height,
                y,
                u,
                v,
                strides: [width, width / 2, width / 2],
            });
            count += 1;
            std::thread::sleep(Duration::from_millis(33));
        }
    });
    stop
}
