//! Video in Matrix calls on the pure-Rust engine: a participant who films or
//! shares a screen, and the engine showing it.
use super::*;

use livekit::{
    options::{TrackPublishOptions, VideoCodec},
    prelude::{LocalTrack, LocalVideoTrack, TrackSource},
    webrtc::{
        video_frame::{I420Buffer, VideoFrame, VideoRotation},
        video_source::{RtcVideoSource, VideoResolution, native::NativeVideoSource},
    },
};

const WIDTH: u32 = 640;
const HEIGHT: u32 = 360;

/// Joins the voice demo's call as Bob, on libwebrtc, and films a moving
/// picture in H264 with simulcast (VP8, with `ICEBREAK_TEST_FILM_CODEC=vp8`),
/// as a camera, for as long as `ICEBREAK_TEST_FILM_SECONDS` says (a minute
/// by default); or, with `ICEBREAK_TEST_FILM_SOURCE=screen`, shares it as a
/// screen. The Rust
/// engine's test runs it as a child; run by hand beside
/// `scripts/ui-session start --matrix rust-webrtc`, it gives the call a
/// camera to show (docs/matrix/rust-webrtc.md).
#[test]
#[ignore = "child process of rust_engine_shows_a_remote_camera, or run by hand"]
fn filming_participant() {
    let root = std::path::PathBuf::from(
        std::env::var("ICEBREAK_TEST_VOICE_ROOT").expect("the voice demo's folder"),
    );
    let seconds: u64 = std::env::var("ICEBREAK_TEST_FILM_SECONDS")
        .ok()
        .and_then(|seconds| seconds.parse().ok())
        .unwrap_or(60);
    let screen = std::env::var("ICEBREAK_TEST_FILM_SOURCE").is_ok_and(|source| source == "screen");
    let codec = if std::env::var("ICEBREAK_TEST_FILM_CODEC").is_ok_and(|codec| codec == "vp8") {
        VideoCodec::VP8
    } else {
        VideoCodec::H264
    };
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    // The call keeps tasks that aren't Send, as the voice worker's does.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(tokio::task::LocalSet::new().run_until(async {
        let manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("rooms.json")).unwrap()).unwrap();
        let bob = Session::restore(root.join("bob")).await.unwrap();
        let sync = bob.start_sync().await.unwrap();
        sync.wait_until_ready().await.unwrap();
        let id = OwnedRoomId::try_from(manifest["voice"].as_str().unwrap()).unwrap();
        let room = bob
            .client
            .get_room(&id)
            .expect("Bob is in the voice channel");
        // libwebrtc, which publishes video; nothing here plays or records.
        let options = call_options(&room).unwrap();
        let (_cancel, cancellation) = watch::channel(false);
        let call = Call::join_cancellable(&room, options, cancellation)
            .await
            .unwrap()
            .expect("Bob joins");
        let source = NativeVideoSource::new(
            VideoResolution {
                width: WIDTH,
                height: HEIGHT,
            },
            false,
        );
        let track =
            LocalVideoTrack::create_video_track("camera", RtcVideoSource::Native(source.clone()));
        call.session()
            .room()
            .local_participant()
            .publish_track(
                LocalTrack::Video(track),
                TrackPublishOptions {
                    source: if screen {
                        TrackSource::Screenshare
                    } else {
                        TrackSource::Camera
                    },
                    video_codec: codec,
                    // A share in layers too: Matrix calls publish with
                    // dynacast, and this SDK turns a single layer off.
                    simulcast: true,
                    ..Default::default()
                },
            )
            .await
            .expect("Bob films");
        call.reassert_local_key_index();
        std::fs::write(root.join("filming"), "yes").unwrap();
        let mut tick = tokio::time::interval(Duration::from_millis(66));
        for count in 0..seconds * 15 {
            tick.tick().await;
            source.capture_frame(&VideoFrame {
                rotation: VideoRotation::VideoRotation0,
                timestamp_us: count as i64 * 66_666,
                frame_metadata: None,
                buffer: picture(count as u32),
            });
        }
        let _ = tokio::time::timeout(Duration::from_secs(10), call.leave()).await;
        sync.stop().await;
    }));
}

/// Alice, on the pure-Rust engine, sees Bob's camera: his tile gets a feed,
/// and once it shows, pictures at its size, decoded from the H264 he encrypts.
#[test]
#[ignore = "requires scripts/test-stack up"]
fn rust_engine_shows_a_remote_camera() {
    a_camera_shows("h264", false);
}

/// The same with Bob's camera in VP8, as Element Call publishes it: it
/// decodes with libvpx where no GPU here decodes VP8.
#[test]
#[ignore = "requires scripts/test-stack up"]
fn rust_engine_shows_a_vp8_camera() {
    a_camera_shows("vp8", false);
}

/// The same on Linux with the window on a GPU that decodes H264: the
/// camera's pictures stay on it, as DMA-BUFs. Not tested where none does.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "requires scripts/test-stack up"]
fn rust_engine_shows_a_camera_on_the_gpu() {
    if let Some(_window) = Window::on_a_gpu_decoding(icebreak_media_hw::VideoCodec::H264) {
        a_camera_shows("h264", true);
    }
}

/// And Bob's VP8 camera on a GPU that decodes VP8 through VA-API.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "requires scripts/test-stack up"]
fn rust_engine_shows_a_vp8_camera_on_the_gpu() {
    if let Some(_window) = Window::on_a_gpu_decoding(icebreak_media_hw::VideoCodec::Vp8) {
        a_camera_shows("vp8", true);
    }
}

/// The window drawing on a GPU, as far as the call's decoders know it.
#[cfg(target_os = "linux")]
struct Window;

#[cfg(target_os = "linux")]
impl Window {
    /// Tells the decoders the window draws on the first GPU that decodes
    /// `codec` through VA-API, if there's one.
    fn on_a_gpu_decoding(codec: icebreak_media_hw::VideoCodec) -> Option<Self> {
        use icebreak_media_hw::{Direction, display, linux::render_nodes, probe};
        let Some(node) = render_nodes()
            .into_iter()
            .find(|node| probe(node, &[]).has(codec, Direction::Decode))
        else {
            eprintln!("no GPU decodes {codec:?} through VA-API: the GPU's decoding isn't tested");
            return None;
        };
        println!("the window draws on {}", node.label());
        display::set(display::Display {
            gpu: true,
            render_node: Some(node.path.display().to_string()),
            formats: Vec::new(),
        });
        Some(Self)
    }
}

#[cfg(target_os = "linux")]
impl Drop for Window {
    fn drop(&mut self) {
        icebreak_media_hw::display::set(icebreak_media_hw::display::Display::default());
    }
}

/// The camera's next picture's size: from the GPU's frames, or the feed.
fn next_picture(feed: &icebreak_model::picture::Feed, gpu: bool) -> Option<(u32, u32)> {
    #[cfg(target_os = "linux")]
    if gpu {
        let picture = feed.gpu_frames()?.take_gpu()?;
        return Some((picture.buffer.width, picture.buffer.height));
    }
    let _ = gpu;
    feed.take(|frame| frame.size())
}

fn a_camera_shows(codec: &str, gpu: bool) {
    crate::test_support::logging();
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let runtime = icebreak_protocol::runtime::BackgroundRuntime::new().unwrap();
    runtime.block_on(async {
        let root = crate::voice_demo::provision().await.unwrap();
        let manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("rooms.json")).unwrap()).unwrap();
        let alice = Session::restore(root.join("alice")).await.unwrap();
        let sync = alice.start_sync().await.unwrap();
        sync.wait_until_ready().await.unwrap();
        let mut controller = Controller::start(alice.lease()).unwrap();
        controller.command(Command::Join(manifest["voice"].as_str().unwrap().into()));
        wait(&mut controller, |state| state.phase == Phase::Connected).await;
        let _bob = film_in(&root, 40, "camera", codec);
        let state = wait(&mut controller, |state| {
            state
                .participants
                .iter()
                .any(|person| !person.local && person.video.is_some())
        })
        .await;
        let feed = state
            .participants
            .iter()
            .find_map(|person| person.video.clone())
            .unwrap();
        // The tile shows: the server sends a layer for it, which decodes.
        feed.show_at(Some((320, 180)));
        let started = std::time::Instant::now();
        let mut sizes = Vec::new();
        while sizes.len() < 10 {
            assert!(
                started.elapsed() < Duration::from_secs(20),
                "only {} pictures in 20 s",
                sizes.len()
            );
            if let Some(size) = next_picture(&feed, gpu) {
                sizes.push(size);
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        println!(
            "Bob's camera: ten pictures in {:?}, sizes {sizes:?}",
            started.elapsed()
        );
        // The CPU makes them at the tile's size; the GPU decodes the layer
        // the server sends, in whole macroblocks.
        let most = if gpu { (640, 368) } else { (320, 180) };
        assert!(
            sizes
                .iter()
                .all(|&(width, height)| width <= most.0 && height <= most.1 && width > 0),
            "pictures are made at the tile's size"
        );
        controller.command(Command::Leave);
        wait(&mut controller, |state| state.phase == Phase::Disconnected).await;
        controller.stop().await;
        sync.stop().await;
    });
}

/// Alice's call drops the tile of a participant whose client crashed: Bob's
/// process is killed mid-call, and though his membership stands until it
/// expires, the SFU lets him go.
#[test]
#[ignore = "requires scripts/test-stack up"]
fn a_crashed_participant_loses_their_tile() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let runtime = icebreak_protocol::runtime::BackgroundRuntime::new().unwrap();
    runtime.block_on(async {
        let root = crate::voice_demo::provision().await.unwrap();
        let manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("rooms.json")).unwrap()).unwrap();
        let alice = Session::restore(root.join("alice")).await.unwrap();
        let sync = alice.start_sync().await.unwrap();
        sync.wait_until_ready().await.unwrap();
        let mut controller = Controller::start(alice.lease()).unwrap();
        controller.command(Command::Join(manifest["voice"].as_str().unwrap().into()));
        wait(&mut controller, |state| state.phase == Phase::Connected).await;
        let bob = film(&root, 60, "camera");
        wait(&mut controller, |state| {
            state
                .participants
                .iter()
                .any(|person| !person.local && person.connected && person.video.is_some())
        })
        .await;
        drop(bob);
        let killed = std::time::Instant::now();
        tokio::time::timeout(Duration::from_secs(60), async {
            loop {
                let state = controller.states.borrow_and_update().clone();
                if state.participants.iter().all(|person| person.local) {
                    return;
                }
                controller.states.changed().await.unwrap();
            }
        })
        .await
        .expect("Bob's tile goes within a minute of his crash");
        println!("Bob's tile went {:?} after his crash", killed.elapsed());
        controller.command(Command::Leave);
        wait(&mut controller, |state| state.phase == Phase::Disconnected).await;
        controller.stop().await;
        sync.stop().await;
    });
}

/// Alice, on the pure-Rust engine, watches Bob's screen share as Discord's
/// streams are watched: his tile offers it, watching shows it, stopping
/// stops it, and watching again shows it again. On Linux Bob shares in VP8,
/// which decodes on the CPU where no GPU here does: the window here has no
/// GPU, and H264 decodes only on one (`share_tests`).
#[test]
#[ignore = "requires scripts/test-stack up"]
fn rust_engine_watches_a_screen_share() {
    crate::test_support::logging();
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let runtime = icebreak_protocol::runtime::BackgroundRuntime::new().unwrap();
    runtime.block_on(async {
        let root = crate::voice_demo::provision().await.unwrap();
        let manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("rooms.json")).unwrap()).unwrap();
        let alice = Session::restore(root.join("alice")).await.unwrap();
        let sync = alice.start_sync().await.unwrap();
        sync.wait_until_ready().await.unwrap();
        let mut controller = Controller::start(alice.lease()).unwrap();
        controller.command(Command::Join(manifest["voice"].as_str().unwrap().into()));
        wait(&mut controller, |state| state.phase == Phase::Connected).await;
        let codec = if cfg!(target_os = "linux") {
            "vp8"
        } else {
            "h264"
        };
        let _bob = film_in(&root, 60, "screen", codec);
        let state = wait(&mut controller, |state| {
            state.participants.iter().any(|person| person.streaming)
        })
        .await;
        let bob = state
            .participants
            .iter()
            .find(|person| person.streaming)
            .map(|person| person.id.clone())
            .unwrap();
        assert!(state.watching.is_empty(), "nothing is watched until asked");
        // Offered a while first: it's unsubscribed meanwhile.
        tokio::time::sleep(Duration::from_secs(2)).await;
        for round in ["watching", "watching again"] {
            controller.command(Command::Watch(bob.clone()));
            let started = std::time::Instant::now();
            let state = wait(&mut controller, |state| {
                state.watching.iter().any(|watching| watching.user == bob)
            })
            .await;
            let frames = state.watching[0].frames.clone().expect("frames to show");
            let size = tokio::time::timeout(Duration::from_secs(20), async {
                loop {
                    if let Some(size) = frames.take(|width, height, _| (width, height)) {
                        return size;
                    }
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            })
            .await
            .expect("a picture within 20 s");
            println!(
                "{round}: first picture after {:?}, {size:?}",
                started.elapsed()
            );
            assert_eq!(size, (WIDTH, HEIGHT));
            wait(&mut controller, |state| {
                state.watching.iter().any(|watching| !watching.opening)
            })
            .await;
            controller.command(Command::StopWatching(bob.clone()));
            wait(&mut controller, |state| state.watching.is_empty()).await;
            // Long enough to be unsubscribed, past constraints' debounce.
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
        controller.command(Command::Leave);
        wait(&mut controller, |state| state.phase == Phase::Disconnected).await;
        controller.stop().await;
        sync.stop().await;
    });
}

/// Runs [`filming_participant`] as a child process for `seconds`, filming
/// a `source`: "camera" or "screen".
fn film(root: &std::path::Path, seconds: u32, source: &str) -> ReceiverProcess {
    film_in(root, seconds, source, "h264")
}

/// As [`film`], in `codec`: "h264" or "vp8".
fn film_in(root: &std::path::Path, seconds: u32, source: &str, codec: &str) -> ReceiverProcess {
    ReceiverProcess(
        std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "voice::tests::video::filming_participant",
                "--ignored",
                "--nocapture",
            ])
            .env("ICEBREAK_TEST_VOICE_ROOT", root)
            .env("ICEBREAK_TEST_FILM_SECONDS", seconds.to_string())
            .env("ICEBREAK_TEST_FILM_SOURCE", source)
            .env("ICEBREAK_TEST_FILM_CODEC", codec)
            .spawn()
            .unwrap(),
    )
}

/// A picture that moves, so every frame has something to encode.
fn picture(count: u32) -> I420Buffer {
    let mut buffer = I420Buffer::new(WIDTH, HEIGHT);
    let (stride_y, _, _) = buffer.strides();
    let (y, u, v) = buffer.data_mut();
    for (row, line) in y.chunks_mut(stride_y as usize).enumerate() {
        for (column, pixel) in line.iter_mut().enumerate() {
            *pixel = ((column as u32 / 4 + row as u32 / 4 + count * 4) % 256) as u8;
        }
    }
    u.fill(70);
    v.fill(170);
    buffer
}
