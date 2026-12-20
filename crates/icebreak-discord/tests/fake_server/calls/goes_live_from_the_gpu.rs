//! Go Live from the GPU, as a share on Linux runs: the test screen's
//! PipeWire source shares a VA-API surface as a compositor would, the
//! capture takes its DMA-BUFs, VA-API encodes them in H264, and the fake
//! Discord, receiving the stream, decodes its first keyframe and finds the
//! picture's colours. Passes without testing where no GPU encodes H264
//! through VA-API or no PipeWire runs; see docs/building.md for Intel's
//! driver in the development shell.

use icebreak_media_hw::{
    Direction, GpuFrame, HwEncoder, VideoCodec,
    linux::{
        render_nodes,
        screencast::{Offer, Picture, Stream},
        test_screen::{self, HEIGHT, Producer, QUARTERS, WIDTH},
        vaapi::{self, VaapiEncoder},
    },
};

use super::*;

unsafe extern "C" {
    /// libwebrtc's `webrtc::InitializePipeWire()`: this binary links
    /// libwebrtc, whose `pw_*` stubs stand in for libpipewire's until it
    /// has loaded it.
    #[link_name = "_ZN6webrtc18InitializePipeWireEv"]
    fn webrtc_initialize_pipewire() -> bool;
}

fn load_pipewire() -> bool {
    // SAFETY: takes nothing, and loads the library once.
    unsafe { webrtc_initialize_pipewire() }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn goes_live_from_the_gpu() {
    let named = std::env::var("LIBVA_DRIVER_NAME").ok();
    let Some(node) = render_nodes().into_iter().find(|node| {
        named
            .as_deref()
            .is_none_or(|named| node.va_driver() == Some(named))
            && vaapi::probe(node, &[])
                .is_ok_and(|found| found.has(VideoCodec::H264, Direction::Encode))
    }) else {
        eprintln!("no GPU encodes H264 through VA-API: Go Live from the GPU not tested");
        return;
    };
    if !test_screen::pipewire_runs() {
        eprintln!("no PipeWire daemon: Go Live from the GPU not tested");
        return;
    }
    icebreak_media_hw::linux::screencast::set_loader(load_pipewire);
    let Fixture {
        _fake,
        discord,
        server,
        guild,
        lounge,
        ..
    } = Fixture::start("goes_live_from_the_gpu").await;
    let assigned = discord.join(&guild, &lounge).await.unwrap();
    let _call = timeout(
        WAIT,
        Call::connect(&assigned, &guild, &lounge, Arc::new(Hearer::default())),
    )
    .await
    .expect("timed out connecting to voice")
    .unwrap();
    let mine = discord.go_live(&guild, &lounge).await.unwrap();
    let sender = StreamSender::start(mine.clone(), WIDTH, HEIGHT, 30, vec![SEND_CODEC]).unwrap();
    timeout(WAIT, async {
        while sender.codec() != Some(SEND_CODEC) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the stream connected");

    // The capture and the encoder hold VA-API's display, which stays on
    // the thread that opened it.
    let sending = std::thread::spawn(move || {
        let display = vaapi::open(&node).unwrap();
        let (_surface, buffer) = test_screen::picture(&display);
        let producer = Producer::start(buffer).unwrap();
        let offer = Offer {
            formats: vaapi::capture_formats(&display),
        };
        let capture = Stream::connect(None, producer.node, offer).unwrap();
        let mut encoder =
            VaapiEncoder::new(&node, VideoCodec::H264, (WIDTH, HEIGHT), 30, 2000).unwrap();
        let mut data = Vec::new();
        for index in 0..10u32 {
            let Some(Picture::Dmabuf(frame)) = capture.take(Duration::from_secs(5)) else {
                panic!("no DMA-BUF came: {:?}", capture.ended());
            };
            let keyframe = sender.take_keyframe_request() || index == 0;
            let keyframe = encoder
                .encode(&GpuFrame::Dmabuf(frame), keyframe, &mut data)
                .unwrap();
            sender.send_at(
                Frame {
                    data: std::mem::take(&mut data).into(),
                    codec: SEND_CODEC,
                    timestamp: index * 3000,
                    keyframe,
                },
                WIDTH,
                HEIGHT,
                30,
            );
        }
        sender
    });
    let sender = tokio::task::spawn_blocking(move || sending.join().unwrap())
        .await
        .unwrap();
    let video = timeout(WAIT, async {
        loop {
            let body = discord
                .download(&format!("{server}/_control/video"), 1 << 16)
                .await
                .unwrap();
            let streams: serde_json::Value = serde_json::from_slice(&body).unwrap();
            let found = streams["received"]
                .as_array()
                .unwrap()
                .iter()
                .find(|found| found["stream"] == mine.stream_key.as_str())
                .cloned();
            if let Some(found) = found.filter(|found| {
                found["frames"].as_u64() >= Some(10)
                    && (found.get("decoded").is_some() || found.get("decodeError").is_some())
            }) {
                return found;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("the fake didn't decode a keyframe");
    drop(sender);
    assert_eq!(video["undecryptable"], 0);
    assert_eq!(video.get("decodeError"), None, "{video}");
    let decoded = &video["decoded"];
    assert_eq!(
        (decoded["width"].as_u64(), decoded["height"].as_u64()),
        (Some(u64::from(WIDTH)), Some(u64::from(HEIGHT)))
    );
    // BGR in the picture, RGB as ffmpeg shows it, near enough after
    // BT.709 and back.
    for (quarter, [b, g, r]) in QUARTERS.iter().enumerate() {
        let shown: Vec<u64> = decoded["quarters"][quarter]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_u64().unwrap())
            .collect();
        for (shown, wanted) in shown.iter().zip([r, g, b]) {
            assert!(
                shown.abs_diff(u64::from(*wanted)) <= 16,
                "quarter {quarter}: {shown:?} for {:?}",
                [r, g, b]
            );
        }
    }
}
