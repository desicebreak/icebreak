//! Go Live from the GPU, as a share on Linux runs, with each encoder a
//! share may use: the test screen, made by Vulkan on each GPU, shared by a
//! PipeWire source as a compositor would, the capture taking its DMA-BUFs,
//! the encoder (Vulkan Video or VA-API) encoding them in each codec it
//! encodes of H264, H265 and AV1, and the fake Discord, receiving each
//! stream, decoding its first keyframe and finding the picture's colours. A picture from another GPU than the encoder's
//! comes in rows, as a share across GPUs does, unless an integrated GPU
//! would read a discrete one's memory.
//!
//! With `ICEBREAK_TEST_GPU` naming a render node, as scripts/test-fake-discord
//! runs it for each GPU, that GPU must encode; without, every encoder found
//! is tested, and none passes without testing.

use icebreak_media_hw::{
    GpuFrame, HwEncoder, VideoCodec,
    frame::{DRM_FORMAT_MOD_LINEAR, DRM_FORMAT_XRGB8888, DmabufBuffer, DmabufFrame, Hold},
    linux::{
        render_nodes,
        screencast::{Offer, Picture, Stream},
        share::{self, Api, Engine},
        test_screen::{self, HEIGHT, Producer, QUARTERS, WIDTH},
        vulkan::{self, TestPicture},
    },
};

use super::*;
// Linked for the symbol below, as the app links it.
use webrtc_sys as _;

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

/// The modifiers `engine` imports XRGB8888 in: any, from its own GPU;
/// rows, from another.
fn modifiers(engine: &Engine, same: bool) -> Vec<u64> {
    engine
        .formats
        .iter()
        .filter(|(fourcc, _)| *fourcc == DRM_FORMAT_XRGB8888)
        .flat_map(|(_, modifiers)| modifiers.iter().copied())
        .filter(|&modifier| same || modifier == DRM_FORMAT_MOD_LINEAR)
        .collect()
}

/// The codecs a share sends, as Discord and the GPU's encoders name them.
const CODECS: [(Codec, VideoCodec); 3] = [
    (Codec::Av1, VideoCodec::Av1),
    (Codec::H265, VideoCodec::H265),
    (Codec::H264, VideoCodec::H264),
];

/// Ten frames of `buffer` encoded by `engine` in `codec`, taken through
/// PipeWire as a share takes them where a daemon runs, and as they are
/// where none does.
fn encode(
    engine: &Engine,
    (codec, sent): (VideoCodec, Codec),
    buffer: Arc<DmabufBuffer>,
    sender: &StreamSender,
) {
    let piped = test_screen::pipewire_runs().then(|| {
        let modifier = buffer.modifier();
        let producer = Producer::start(buffer.clone()).unwrap();
        let offer = Offer {
            formats: vec![(DRM_FORMAT_XRGB8888, vec![modifier])],
            camera: None,
        };
        let capture = Stream::connect(None, producer.node, offer).unwrap();
        (producer, capture)
    });
    let mut encoder = engine.open(codec, (WIDTH, HEIGHT), 30, 2000).unwrap();
    let mut data = Vec::new();
    for index in 0..10u32 {
        let frame = match &piped {
            Some((_, capture)) => match capture.take(Duration::from_secs(5)) {
                Some(Picture::Dmabuf(frame)) => frame,
                _ => panic!("no DMA-BUF came: {:?}", capture.ended()),
            },
            None => DmabufFrame {
                buffer: buffer.clone(),
                orientation: Default::default(),
                hold: Hold::none(),
            },
        };
        let keyframe = sender.take_keyframe_request() || index == 0;
        let keyframe = encoder
            .encode(&GpuFrame::Dmabuf(frame), keyframe, &mut data)
            .unwrap();
        sender.send_at(
            Frame {
                data: std::mem::take(&mut data).into(),
                codec: sent,
                timestamp: index * 3000,
                keyframe,
            },
            WIDTH,
            HEIGHT,
            30,
        );
        // At the stream's rate: the sender keeps four frames waiting, and
        // drops one past that.
        std::thread::sleep(Duration::from_millis(33));
    }
}

/// Checks the fake's decoded keyframe of the newest stream: the test
/// screen, its colours near enough after BT.601 and back.
async fn decoded(discord: &Discord, server: &str, stream_key: &str, label: &str) {
    let video = wait_for_stream_video(discord, server, stream_key, |found| {
        found["frames"].as_u64() >= Some(10)
            && (found.get("decoded").is_some() || found.get("decodeError").is_some())
    })
    .await;
    assert_eq!(video["undecryptable"], 0, "{label}");
    assert_eq!(video.get("decodeError"), None, "{label}: {video}");
    let decoded = &video["decoded"];
    assert_eq!(
        (decoded["width"].as_u64(), decoded["height"].as_u64()),
        (Some(u64::from(WIDTH)), Some(u64::from(HEIGHT))),
        "{label}"
    );
    // BGR in the picture, RGB as ffmpeg shows it.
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
                "{label}: quarter {quarter}: {shown:?} for {:?}",
                [r, g, b]
            );
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn goes_live_from_the_gpu() {
    let required = std::env::var_os("ICEBREAK_TEST_GPU").map(std::path::PathBuf::from);
    let mut engines = share::engines(None, &[]);
    // VA-API too where Vulkan Video encodes, which a share asks only when
    // Vulkan Video fails.
    for node in render_nodes() {
        let asked = |engine: &Engine| engine.api == Api::Vaapi && engine.node == node;
        if !engines.iter().any(asked)
            && let Ok(engine) = share::probe(Api::Vaapi, &node)
        {
            engines.push(engine);
        }
    }
    let engines: Vec<Engine> = engines
        .into_iter()
        .filter(|engine| {
            required
                .as_ref()
                .is_none_or(|required| engine.node.path == *required)
        })
        .collect();
    if engines.is_empty() {
        assert!(
            required.is_none(),
            "{required:?} encodes no share; see the log for why"
        );
        eprintln!("no GPU encodes a share: Go Live from the GPU not tested");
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
    for engine in &engines {
        for source in render_nodes() {
            let same = source.path == engine.node.path;
            let label = format!("{} from {}", engine.label(), source.label());
            // An integrated GPU can't read a discrete one's memory; a share
            // doesn't ask it to (`share::engines`).
            if !same
                && vulkan::integrated(&engine.node).unwrap_or(true)
                && !vulkan::integrated(&source).unwrap_or(false)
            {
                eprintln!("{label}: not shared, as a share wouldn't");
                continue;
            }
            let picture = match TestPicture::new(&source, &modifiers(engine, same)) {
                Ok(picture) => picture,
                Err(error) => {
                    // Its own GPU makes a picture it takes; another may not.
                    assert!(!same, "{label}: {error:#}");
                    eprintln!("{label}: no picture to share: {error:#}");
                    continue;
                }
            };
            for &(sent, codec) in CODECS
                .iter()
                .filter(|(_, codec)| engine.codecs.contains(codec))
            {
                let label = format!("{codec:?} on {label}");
                // A stream of its own, whose first keyframe the fake decodes.
                let sender =
                    StreamSender::start(mine.clone(), WIDTH, HEIGHT, 30, vec![sent]).unwrap();
                timeout(WAIT, async {
                    while sender.codec() != Some(sent) {
                        tokio::time::sleep(Duration::from_millis(20)).await;
                    }
                })
                .await
                .expect("the stream connected");
                let (engine, buffer) = (engine.clone(), picture.buffer.clone());
                let sender = tokio::task::spawn_blocking(move || {
                    encode(&engine, (codec, sent), buffer, &sender);
                    sender
                })
                .await
                .unwrap();
                decoded(&discord, server, &mine.stream_key, &label).await;
                drop(sender);
                eprintln!("{label}: decoded");
            }
        }
    }
}
