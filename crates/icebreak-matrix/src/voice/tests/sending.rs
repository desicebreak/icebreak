//! Video the pure-Rust engine sends: Alice's camera, from her voice worker,
//! reaching Bob on libwebrtc, encrypted under her MatrixRTC key.
use super::*;

use futures_util::StreamExt;
use livekit::{
    prelude::{RemoteTrack, TrackSource},
    webrtc::video_stream::native::NativeVideoStream,
};
use matrix_rtc_media::{Dimensions, MediaConstraints, VideoDetail};

/// Joins the voice demo's call as Bob, on libwebrtc, and watches the first
/// camera anyone else publishes, as the window's tile asks for it at
/// 640×360. Once 20 pictures have come, writes their size and how long the
/// first took to `watched` in the voice demo's folder, and leaves after
/// `ICEBREAK_TEST_WATCH_SECONDS` (30 by default).
#[test]
#[ignore = "child process of rust_engine_sends_its_camera"]
fn watching_participant() {
    let root = std::path::PathBuf::from(
        std::env::var("ICEBREAK_TEST_VOICE_ROOT").expect("the voice demo's folder"),
    );
    let seconds: u64 = std::env::var("ICEBREAK_TEST_WATCH_SECONDS")
        .ok()
        .and_then(|seconds| seconds.parse().ok())
        .unwrap_or(30);
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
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
        let options = call_options(&room).unwrap();
        let (_cancel, cancellation) = watch::channel(false);
        let call = Call::join_cancellable(&room, options, cancellation)
            .await
            .unwrap()
            .expect("Bob joins");
        let joined = std::time::Instant::now();
        let deadline = joined + Duration::from_secs(seconds);
        // Alice's camera, once the server sends it.
        let track = loop {
            assert!(std::time::Instant::now() < deadline, "no camera came");
            let people = call.subscribe_participants().borrow().clone();
            for person in people.iter().filter(|person| !person.is_local) {
                call.set_constraints(
                    &person.member_id,
                    MediaStreamKind::Camera,
                    MediaConstraints {
                        visible: true,
                        detail: VideoDetail::Dimensions(Dimensions {
                            width: 640,
                            height: 360,
                        }),
                        ..MediaConstraints::default()
                    },
                );
            }
            let camera = call
                .session()
                .room()
                .remote_participants()
                .values()
                .flat_map(|participant| participant.track_publications().into_values())
                .filter(|publication| publication.source() == TrackSource::Camera)
                .find_map(|publication| match publication.track() {
                    Some(RemoteTrack::Video(track)) => Some(track),
                    _ => None,
                });
            if let Some(track) = camera {
                break track;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        };
        let mut pictures = NativeVideoStream::new(track.rtc_track());
        let mut first = None;
        let mut count = 0;
        while std::time::Instant::now() < deadline {
            let Ok(Some(picture)) =
                tokio::time::timeout(Duration::from_secs(1), pictures.next()).await
            else {
                continue;
            };
            let size = (picture.buffer.width(), picture.buffer.height());
            let first = *first.get_or_insert((size, joined.elapsed()));
            count += 1;
            if count == 20 {
                let ((width, height), after) = first;
                let report = format!("{width}x{height} {}", after.as_millis());
                std::fs::write(root.join("watched"), report).unwrap();
            }
        }
        let _ = tokio::time::timeout(Duration::from_secs(10), call.leave()).await;
        sync.stop().await;
    }));
}

/// Alice, on the pure-Rust engine, turns her camera on: her tile shows it,
/// and Bob, on libwebrtc, decrypts and shows it, the first of its layers he
/// asks for. Off and on again, it comes back.
#[test]
#[ignore = "requires scripts/test-stack up"]
fn rust_engine_sends_its_camera() {
    crate::test_support::logging();
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    // SAFETY: set before the voice worker's threads start, read by them.
    unsafe { std::env::set_var("ICEBREAK_CAMERA_TEST_PATTERN", "1") };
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
        let state = wait(&mut controller, |state| state.phase == Phase::Connected).await;
        assert!(state.can_film);
        controller.command(Command::Camera("test-pattern".into()));
        for round in ["on", "on again"] {
            controller.command(Command::Video(true));
            let state = wait(&mut controller, |state| {
                state.camera_phase == CameraPhase::On
            })
            .await;
            let local = state.participants.iter().find(|person| person.local);
            assert!(
                local.is_some_and(|alice| alice.video.is_some()),
                "a self-view"
            );
            println!("camera {round}");
            if round == "on" {
                controller.command(Command::Video(false));
                wait(&mut controller, |state| {
                    state.camera_phase == CameraPhase::Off
                })
                .await;
            }
        }
        let _ = std::fs::remove_file(root.join("watched"));
        let _bob = watch_cameras(&root, 40);
        let watched = tokio::time::timeout(Duration::from_secs(40), async {
            loop {
                if let Ok(watched) = std::fs::read_to_string(root.join("watched")) {
                    return watched;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
        .await
        .expect("Bob shows Alice's camera");
        println!("Bob, on libwebrtc: {watched} ms after joining");
        let size = watched.split(' ').next().unwrap();
        // The test pattern is 640×360; Bob asked for that size.
        assert_eq!(size, "640x360");
        controller.command(Command::Leave);
        wait(&mut controller, |state| state.phase == Phase::Disconnected).await;
        controller.stop().await;
        sync.stop().await;
    });
}

/// Runs [`watching_participant`] as a child process for `seconds`.
fn watch_cameras(root: &std::path::Path, seconds: u32) -> ReceiverProcess {
    ReceiverProcess(
        std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "voice::tests::sending::watching_participant",
                "--ignored",
                "--nocapture",
            ])
            .env("ICEBREAK_TEST_VOICE_ROOT", root)
            .env("ICEBREAK_TEST_WATCH_SECONDS", seconds.to_string())
            .spawn()
            .unwrap(),
    )
}
