//! Live: this account's screen shared in a call on the pure-Rust engine,
//! as the call shares it (`voice::rust_sharing`): the test screen, made on
//! a GPU and shared by a PipeWire source in this process as a compositor
//! shares a screen, captured as DMA-BUFs, encoded to H264 on the GPU
//! (`icebreak_media::call_share`) and published as the call's screen
//! share. A Rust viewer must decode the test screen's four colours at the
//! size sent, and libwebrtc must show it.
//!
//! Needs the local stack (`scripts/test-stack up`), a PipeWire daemon and
//! a GPU that encodes H264; it passes without testing where either is
//! missing:
//!
//! ```sh
//! cargo test --profile fast -p icebreak-matrix \
//!   share_tests -- --ignored --nocapture --test-threads 1
//! ```

use std::time::{Duration, Instant};

use icebreak_discord_voice_net::rtp::Codec;
use icebreak_livekit::{ConnectOptions, Room};
use icebreak_media::call_share::{Event, Pick};
use icebreak_media::decode::Decoder;
use icebreak_media_hw::VideoCodec;
use icebreak_media_hw::frame::DRM_FORMAT_XRGB8888;
use icebreak_media_hw::linux::share;
use icebreak_media_hw::linux::test_screen::{self, Producer, YUV};
use icebreak_media_hw::linux::vulkan::TestPicture;
use icebreak_model::voice::{Resolution, SharePhase, State, StreamQuality};
use tokio::time::timeout;

use super::camera_tests::{Publisher, room};
use super::send_tests::{URL, libwebrtc_watches, next, subscribed, token};
use super::video::VideoSources;
use crate::voice::rust_sharing::Sharing;

const SIZE: (u32, u32) = (1280, 720);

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
    viewer.close().await;

    libwebrtc_watches(&room, false).await;

    sharing.stop(&mut state).await;
    assert!(state.sharing.is_none());
    sender.close().await;
    drop(producer);
}
