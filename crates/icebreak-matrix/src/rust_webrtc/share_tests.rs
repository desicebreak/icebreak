//! Live: this account's screen shared in a call on the pure-Rust engine,
//! as the call shares it (`voice::rust_sharing`): the test screen, made on
//! a GPU and shared by a PipeWire source in this process as a compositor
//! shares a screen, captured as DMA-BUFs, encoded to H264 on the GPU
//! (`icebreak_media::call_share`) and published as the call's screen
//! share. A Rust viewer must decode the test screen's four colours at the
//! size sent, on the CPU and, as a watched share is, on a GPU that decodes
//! H264 into DMA-BUFs for the window; and libwebrtc must show it.
//!
//! Needs the local stack (`scripts/test-stack up`), a PipeWire daemon and
//! a GPU that encodes H264; it passes without testing where either is
//! missing:
//!
//! ```sh
//! cargo test --profile fast -p icebreak-matrix \
//!   share_tests -- --ignored --nocapture --test-threads 1
//! ```

use std::sync::{Arc, atomic::AtomicBool};
use std::time::{Duration, Instant};

use icebreak_discord_voice_net::rtp::Codec;
use icebreak_livekit::{ConnectOptions, Room};
use icebreak_media::call_share::{Event, Pick};
use icebreak_media::decode::Decoder;
use icebreak_media_hw::frame::DRM_FORMAT_XRGB8888;
use icebreak_media_hw::linux::test_screen::{self, Producer, YUV};
use icebreak_media_hw::linux::vulkan::TestPicture;
use icebreak_media_hw::linux::{render_nodes, share, vaapi};
use icebreak_media_hw::{Direction, VideoCodec, display};
use icebreak_model::frames::Frames;
use icebreak_model::voice::{Resolution, SharePhase, State, StreamQuality};
use tokio::sync::Notify;
use tokio::time::timeout;

use super::camera_tests::{Publisher, room};
use super::send_tests::{URL, libwebrtc_watches, next, subscribed, token};
use super::video::VideoSources;
use crate::voice::{rust_gpu_video, rust_sharing::Sharing};

const SIZE: (u32, u32) = (1280, 720);

/// The share decoded as a watched one is, on the GPU a window draws on that
/// decodes H264 through VA-API, its pictures handed over as DMA-BUFs. Not
/// tested where no GPU does, or with `LIBVA_DRIVER_NAME` naming another's
/// driver.
async fn decodes_on_the_gpu(remote: &icebreak_livekit::RemoteVideoTrack) {
    let named = std::env::var("LIBVA_DRIVER_NAME").ok();
    let Some(node) = render_nodes().into_iter().find(|node| {
        named
            .as_deref()
            .is_none_or(|named| node.va_driver() == Some(named))
            && vaapi::probe(node, &[])
                .is_ok_and(|found| found.has(VideoCodec::H264, Direction::Decode))
    }) else {
        eprintln!("no GPU decodes H264 through VA-API: the GPU's decoding isn't tested");
        return;
    };
    display::set(display::Display {
        gpu: true,
        render_node: Some(node.path.display().to_string()),
        formats: Vec::new(),
    });
    let frames = Arc::new(Frames::create(64, 64).expect("the share's frames"));
    let (showing, shown) = (Arc::new(AtomicBool::new(false)), Arc::new(Notify::new()));
    let decoding = std::thread::spawn({
        let (remote, frames) = (remote.clone(), Arc::clone(&frames));
        let (showing, shown) = (Arc::clone(&showing), Arc::clone(&shown));
        move || {
            rust_gpu_video::show(
                &remote,
                &frames,
                (&showing, &Default::default()),
                &shown,
                (|_| false, |_, _, _| ()),
            );
        }
    });
    remote.request_keyframe();
    timeout(Duration::from_secs(10), shown.notified())
        .await
        .expect("the GPU shows the share");
    let deadline = Instant::now() + Duration::from_secs(5);
    let picture = loop {
        if let Some(picture) = frames.take_gpu() {
            break picture;
        }
        assert!(Instant::now() < deadline, "no DMA-BUF reached the window");
        tokio::time::sleep(Duration::from_millis(10)).await;
    };
    let size = (picture.buffer.width, picture.buffer.height);
    println!("share: {} decoded it on the GPU, {size:?}", node.label());
    // The decoder's surfaces are of the coded size, whole macroblocks.
    assert_eq!(size.0, SIZE.0);
    assert!((SIZE.1..SIZE.1 + 16).contains(&size.1), "{size:?}");
    drop(picture);
    assert!(!decoding.is_finished(), "the GPU decodes on");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the local stack: scripts/test-stack up"]
async fn rust_engine_shares_a_screen_on_the_gpu() {
    crate::test_support::logging();
    if !test_screen::pipewire_runs() {
        eprintln!("no PipeWire daemon: the share isn't tested");
        return;
    }
    // The test screen's PipeWire source loads PipeWire before the share.
    icebreak_media::pipewire::ready();
    let engines = share::engines(None, &[]);
    let Some(engine) = engines
        .iter()
        .find(|engine| engine.codecs.contains(&VideoCodec::H264))
    else {
        eprintln!("no GPU encodes H264: the share isn't tested");
        return;
    };
    let modifiers: Vec<u64> = engine
        .formats
        .iter()
        .filter(|(fourcc, _)| *fourcc == DRM_FORMAT_XRGB8888)
        .flat_map(|(_, modifiers)| modifiers.iter().copied())
        .collect();
    let screen = TestPicture::sized(&engine.node, &modifiers, SIZE).expect("the test screen");
    let producer = Producer::start(screen.buffer.clone()).expect("the test screen's source");
    drop(engines);

    let room = room("sharing").await;
    let (sender, _sender_events) =
        Room::connect(URL, &token(&room, "sender"), ConnectOptions::default())
            .await
            .expect("the sender joins");
    let sources = VideoSources::default();
    let publisher = Publisher {
        room: &sender,
        sources: sources.clone(),
    };
    let mut sharing = Sharing::new(&sources);
    let mut state = State::default();
    let quality = StreamQuality {
        resolution: Resolution::P720,
        fps: 30,
        ..StreamQuality::default()
    };
    let started = Instant::now();
    sharing.start(
        &mut state,
        (quality, Resolution::P720),
        Pick::Node(producer.node),
        None,
    );
    assert_eq!(state.error, None);
    let event = timeout(Duration::from_secs(20), sharing.next())
        .await
        .expect("the share's first picture");
    assert_eq!(
        event,
        Event::Size {
            sent: SIZE,
            source: SIZE
        }
    );
    sharing.on(&publisher, &mut state, event).await;
    let shown = state.sharing.as_ref().expect("the share shows");
    assert_eq!(shown.phase, SharePhase::Live, "{:?}", state.error);
    assert_eq!(shown.source_size, Some(SIZE));
    println!("share: published after {:?}", started.elapsed());

    let (viewer, mut events) =
        Room::connect(URL, &token(&room, "viewer"), ConnectOptions::default())
            .await
            .expect("the Rust viewer joins");
    let remote = subscribed(&mut events).await;
    remote.set_view(Some((0, 0))).await;
    let mut frames = remote.frames();
    let mut decoder = Decoder::with_threads(Codec::H264, 1).expect("an H264 decoder");
    let mut frame = loop {
        let frame = next(&mut frames, Duration::from_secs(10)).await;
        if frame.keyframe {
            break frame;
        }
    };
    println!(
        "share: the Rust viewer's keyframe after {:?}",
        started.elapsed()
    );
    loop {
        if let Some(picture) = decoder.decode(&frame.data).expect("the frame decodes") {
            let picture = picture.i420();
            assert_eq!((picture.width, picture.height), SIZE);
            // The middle of each quarter, in luma and in chroma.
            for (quarter, &(x, y)) in [(1, 1), (3, 1), (3, 3), (1, 3)].iter().enumerate() {
                let (x, y) = (x * SIZE.0 / 4, y * SIZE.1 / 4);
                let luma = picture.y[(y * picture.strides[0] + x) as usize];
                let at = ((y / 2) * picture.strides[1] + x / 2) as usize;
                let shown = [luma, picture.u[at], picture.v[at]];
                for (shown, wanted) in shown.into_iter().zip(YUV[quarter]) {
                    assert!(
                        shown.abs_diff(wanted) <= 12,
                        "quarter {quarter}: {shown} for {wanted}"
                    );
                }
            }
            break;
        }
        frame = next(&mut frames, Duration::from_secs(2)).await;
    }
    drop(frames);
    decodes_on_the_gpu(&remote).await;
    viewer.close().await;

    libwebrtc_watches(&room, false).await;

    sharing.stop(&mut state).await;
    assert!(state.sharing.is_none());
    sender.close().await;
    drop(producer);
}
