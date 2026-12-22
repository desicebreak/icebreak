//! An HDR screen shared from end to end: the test source's 10-bit PQ
//! picture through PipeWire, the tone map and each GPU's encoder, its luma
//! as ffmpeg decodes it. Run with `ANV_DEBUG=video-encode` for Intel's
//! encoder.

use std::{io::Write as _, time::Duration};

use anyhow::Result;
use pipewire::spa::sys;

use super::{
    Offer, Picture, Stream,
    output::{Hdr, Kind, Output, Source},
};
use crate::{
    GpuFrame, HwEncoder, VideoCodec,
    color::Color,
    frame::DRM_FORMAT_XRGB2101010,
    linux::{
        nodes::{RenderNode, render_nodes},
        test_screen::{HEIGHT, Producer, WIDTH, pipewire_runs},
        vulkan::{
            self, TestPicture, VulkanEncoder,
            hdr_tests::{PEAK, expected, middle, patches, texel},
        },
    },
};

fn screen() -> Source {
    Source {
        kind: Some(Kind::Monitor),
        name: Some("DP-2".to_owned()),
        ..Source::default()
    }
}

fn hdr_output() -> Result<Vec<Output>> {
    Ok(vec![Output {
        name: Some("DP-2".to_owned()),
        hdr: Some(Hdr {
            wide: true,
            peak_nits: Some(PEAK),
        }),
        ..Output::default()
    }])
}

fn sdr_output() -> Result<Vec<Output>> {
    Ok(vec![Output {
        name: Some("DP-2".to_owned()),
        ..Output::default()
    }])
}

/// The luma plane of ffmpeg's first picture of an H264 `stream`.
fn decoded(stream: &[u8]) -> Option<Vec<u8>> {
    let mut ffmpeg = std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-f",
            "h264",
            "-i",
            "pipe:0",
            "-frames:v",
            "1",
        ])
        .args(["-f", "rawvideo", "-pix_fmt", "yuv420p", "pipe:1"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .ok()?;
    ffmpeg.stdin.take()?.write_all(stream).ok()?;
    let mut output = ffmpeg.wait_with_output().ok()?.stdout;
    assert_eq!(output.len(), (WIDTH * HEIGHT * 3 / 2) as usize);
    output.truncate((WIDTH * HEIGHT) as usize);
    Some(output)
}

/// Encodes what `stream` captures, checks its colours are `color` and its
/// decoded luma is the patches', tone mapped or not.
fn check(node: &RenderNode, stream: &Stream, color: Color, label: &str) {
    let Some(Picture::Dmabuf(frame)) = stream.take(Duration::from_secs(5)) else {
        panic!("{label}: no picture: {:?}", stream.ended());
    };
    assert_eq!(frame.buffer.fourcc, DRM_FORMAT_XRGB2101010, "{label}");
    assert_eq!(frame.buffer.color, color, "{label}");
    let mut encoder =
        VulkanEncoder::new(node, VideoCodec::H264, (WIDTH, HEIGHT), 30, 4000).unwrap();
    let mut stream = Vec::new();
    encoder
        .encode(&GpuFrame::Dmabuf(frame), true, &mut stream)
        .unwrap_or_else(|error| panic!("{label}: {error:#}"));
    let Some(luma) = decoded(&stream) else {
        eprintln!("no ffmpeg: {label} not decoded");
        return;
    };
    let hdr = color != Color::SRGB;
    let mut shown = Vec::new();
    for (index, (name, codes)) in patches().into_iter().enumerate() {
        let (x, y) = middle(index);
        let found = luma[(y * WIDTH + x) as usize];
        let wanted = expected(codes, hdr)[0];
        assert!(
            (f64::from(found) - wanted).abs() <= 3.0,
            "{label}, {name}: {found}, not {wanted:.1}"
        );
        shown.push(found);
    }
    eprintln!("{label}: decoded luma {shown:?}");
}

#[test]
fn shares_an_hdr_screen_tone_mapped_from_each_gpu() {
    if !pipewire_runs() {
        eprintln!("no PipeWire: not shared");
        return;
    }
    for node in &render_nodes() {
        let encodes = match vulkan::probe(node) {
            Ok(encodes) if encodes.codecs.contains(&VideoCodec::H264) => encodes,
            Ok(_) | Err(_) => {
                eprintln!("{} encodes no H264 through Vulkan", node.label());
                continue;
            }
        };
        let modifiers = encodes
            .formats
            .iter()
            .find(|(fourcc, _)| *fourcc == DRM_FORMAT_XRGB2101010)
            .map(|(_, modifiers)| modifiers.clone())
            .expect("a 10-bit format to capture");
        let kind = (DRM_FORMAT_XRGB2101010, Color::SRGB);
        let picture = TestPicture::filled(node, &modifiers, (WIDTH, HEIGHT), kind, &texel).unwrap();
        let offer = || Offer {
            formats: encodes.formats.clone(),
            camera: None,
        };
        let label = |case: &str| format!("{case} on {}", node.label());

        // A compositor that says its colours and insists on it.
        let pq = (
            sys::SPA_VIDEO_TRANSFER_SMPTE2084,
            sys::SPA_VIDEO_COLOR_PRIMARIES_BT2020,
        );
        let producer = Producer::saying(picture.buffer.clone(), Some(pq)).unwrap();
        let stream = Stream::connect(None, producer.node, offer()).unwrap();
        check(node, &stream, Color::pq(None), &label("labelled PQ"));
        drop((stream, producer));

        // One that says nothing, sharing an output in HDR, then in SDR.
        let producer = Producer::start(picture.buffer.clone()).unwrap();
        let stream = Stream::seeing(producer.node, offer(), screen(), hdr_output).unwrap();
        check(
            node,
            &stream,
            Color::pq(Some(PEAK)),
            &label("unlabelled, HDR output"),
        );
        drop(stream);
        let stream = Stream::seeing(producer.node, offer(), screen(), sdr_output).unwrap();
        check(node, &stream, Color::SRGB, &label("unlabelled, SDR output"));
    }
}
