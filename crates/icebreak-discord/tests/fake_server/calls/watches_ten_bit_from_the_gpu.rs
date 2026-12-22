//! Watching 10-bit streams as a viewer on Linux does: Bob's recordings come
//! over the fake Discord's stream connection, and a GPU decodes them into
//! P010 DMA-BUFs that say their colours. H264 High 10, which no GPU here
//! decodes, fails as unsupported.
//!
//! With `ICEBREAK_TEST_GPU` naming a render node, as scripts/test-fake-discord
//! runs it for each GPU, that GPU must decode Main 10; without, every one
//! that does is tested, and none passes without testing.

use icebreak_media_hw::{
    Capabilities, Direction, GpuFrame, HwDecoder, VideoCodec,
    color::{Color, Transfer},
    frame::{DRM_FORMAT_P010, Orientation},
    linux::{
        RenderNode, render_nodes,
        vaapi::{Unsupported, VaapiDecoder},
    },
};

use super::*;

/// The fake's recording, the codec it's in, and what its pictures say.
const RECORDINGS: [(&str, &str, Codec, VideoCodec, Transfer); 3] = [
    (
        "stream-h265-pq.h265",
        "h265",
        Codec::H265,
        VideoCodec::H265,
        Transfer::Pq,
    ),
    (
        "stream-h265-hlg.h265",
        "h265",
        Codec::H265,
        VideoCodec::H265,
        Transfer::Hlg,
    ),
    (
        "stream-av1-pq.obu",
        "av1",
        Codec::Av1,
        VideoCodec::Av1,
        Transfer::Pq,
    ),
];

/// The colours of each picture `decoder` makes of `frames`.
fn pictures(decoder: &mut VaapiDecoder, frames: &[(Codec, Vec<u8>, bool)]) -> Vec<Color> {
    frames
        .iter()
        .filter_map(|(_, data, _)| {
            let decoded = decoder.decode(data, Orientation::default()).unwrap()?;
            let GpuFrame::Dmabuf(frame) = decoded.frame else {
                panic!("VA-API gave a picture that is not a DMA-BUF");
            };
            assert_eq!(frame.buffer.fourcc, DRM_FORMAT_P010);
            assert_eq!((decoded.width, decoded.height), (320, 180));
            Some(frame.buffer.color)
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn watches_ten_bit_from_the_gpu() {
    let required = std::env::var_os("ICEBREAK_TEST_GPU").map(std::path::PathBuf::from);
    let gpus: Vec<(RenderNode, Capabilities)> = render_nodes()
        .into_iter()
        .filter(|node| {
            required
                .as_ref()
                .is_none_or(|required| node.path == *required)
        })
        .map(|node| {
            let capabilities = icebreak_media_hw::probe(&node, &[]);
            (node, capabilities)
        })
        .filter(|(_, capabilities)| capabilities.ten_bit.contains(&VideoCodec::H265))
        .collect();
    if gpus.is_empty() {
        assert!(
            required.is_none(),
            "{required:?} decodes no Main 10; see the log for why"
        );
        eprintln!("no GPU decodes Main 10: watching 10-bit streams not tested");
        return;
    }
    let Fixture {
        _fake,
        discord,
        server,
        guild,
        lounge,
        bob,
        ..
    } = Fixture::start("watches_ten_bit_from_the_gpu").await;
    let assigned = discord.join(&guild, &lounge).await.unwrap();
    let _call = timeout(
        WAIT,
        Call::connect(&assigned, &guild, &lounge, Arc::new(Quiet)),
    )
    .await
    .expect("timed out connecting to voice")
    .unwrap();
    let watched = discord
        .watch(&stream::key(&guild, &lounge, &bob))
        .await
        .unwrap();
    let decodes = vec![Codec::Av1, Codec::H265, Codec::H264];
    for (recording, name, sent, codec, transfer) in RECORDINGS {
        post_control(server, "/_control/stream-recording", recording);
        stream_codec(server, name);
        let (from, decodes) = (watched.clone(), decodes.clone());
        let frames = tokio::task::spawn_blocking(move || watch_frames(&from, decodes, 12))
            .await
            .unwrap();
        for (node, capabilities) in &gpus {
            if !capabilities.has(codec, Direction::Decode) || !capabilities.ten_bit.contains(&codec)
            {
                eprintln!("{}: no 10-bit {codec:?}", node.label());
                continue;
            }
            assert!(frames.iter().all(|(received, _, _)| *received == sent));
            let mut decoder = VaapiDecoder::new(node, codec, &[]).unwrap();
            let colors = pictures(&mut decoder, &frames);
            assert_eq!(colors.len(), frames.len(), "{recording}");
            for color in &colors {
                assert_eq!(color.transfer, transfer, "{recording}");
            }
            eprintln!("{}: {recording}: {:?}", decoder.engine(), colors[0]);
        }
    }
    post_control(
        server,
        "/_control/stream-recording",
        "stream-h264-10bit.h264",
    );
    stream_codec(server, "h264");
    let frames = tokio::task::spawn_blocking(move || watch_frames(&watched, decodes, 3))
        .await
        .unwrap();
    assert!(frames[0].2, "starts with a keyframe");
    for (node, capabilities) in &gpus {
        if !capabilities.has(VideoCodec::H264, Direction::Decode) {
            continue;
        }
        let mut decoder = VaapiDecoder::new(node, VideoCodec::H264, &[]).unwrap();
        let error = decoder
            .decode(&frames[0].1, Orientation::default())
            .map(|_| ())
            .expect_err("H264 High 10 decodes on no GPU here");
        assert!(error.downcast_ref::<Unsupported>().is_some(), "{error:#}");
        eprintln!("{}: {error:#}", decoder.engine());
    }
}
