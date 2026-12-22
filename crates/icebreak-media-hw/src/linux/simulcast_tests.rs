//! A camera's picture encoded into three H264 layers on each GPU, through
//! each API that encodes there: each layer a stream of its own size from
//! the one upload, starting with a keyframe, its colours right where
//! ffmpeg is installed to decode it; a layer not wanted gets nothing; and
//! the self-view comes back from the same upload.

use std::io::Write as _;

use crate::linux::{
    share::{Api, engines},
    simulcast::Layer,
    test_screen::{self, QUARTERS},
};
use crate::{
    VideoCodec,
    frame::{DRM_FORMAT_NV12, DRM_FORMAT_YUYV, Shared},
};

const LAYERS: [Layer; 3] = [((1280, 720), 1700), ((640, 360), 450), ((320, 180), 160)];

/// ffmpeg's first picture of an H264 `stream`, as RGB rows, if ffmpeg is
/// installed.
fn decode(stream: &[u8], (width, height): (u32, u32)) -> Option<Vec<u8>> {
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
        .args(["-f", "rawvideo", "-pix_fmt", "rgb24", "pipe:1"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .ok()?;
    ffmpeg.stdin.take()?.write_all(stream).ok()?;
    let output = ffmpeg.wait_with_output().ok()?;
    assert!(output.status.success(), "ffmpeg didn't decode the stream");
    assert_eq!(output.stdout.len(), (width * height * 3) as usize);
    Some(output.stdout)
}

/// NAL unit types after start codes, but SEI messages (6), which FFmpeg's
/// VA-API encoder puts before a keyframe's picture and decoders may skip.
fn units(stream: &[u8]) -> Vec<u8> {
    stream
        .windows(4)
        .filter(|start| start[..3] == [0, 0, 1])
        .map(|start| start[3] & 0x1f)
        .filter(|&unit| unit != 6)
        .collect()
}

#[test]
fn encodes_a_cameras_layers_from_one_upload_on_each_gpu() {
    let (width, height) = LAYERS[0].0;
    for (fourcc, name) in [(DRM_FORMAT_NV12, "NV12"), (DRM_FORMAT_YUYV, "YUY2")] {
        let (bytes, stride) = test_screen::filmed(fourcc, width, height);
        let picture = Shared {
            fourcc,
            width,
            height,
            stride,
            bytes: &bytes,
        };
        for engine in engines(None, &[]) {
            if !engine.codecs.contains(&VideoCodec::H264) {
                continue;
            }
            let label = format!("{} from {name}", engine.label());
            let mut encoder = engine
                .open_layers(VideoCodec::H264, &LAYERS, 30)
                .unwrap_or_else(|error| panic!("{label}: {error:#}"));
            assert_eq!(
                encoder.sizes(),
                LAYERS.map(|(size, _)| size).to_vec(),
                "{label}"
            );
            let mut outs = vec![Vec::new(); LAYERS.len()];
            let mut streams = vec![Vec::new(); LAYERS.len()];
            for index in 0..6 {
                let keyframes = [index == 0; 3];
                let encoded = encoder
                    .encode_shared(&picture, &[true; 3], &keyframes, &mut outs)
                    .unwrap_or_else(|error| panic!("{label}: frame {index}: {error:#}"));
                for (layer, key) in encoded.into_iter().enumerate() {
                    let key = key.unwrap_or_else(|| panic!("{label}: layer {layer} {index}"));
                    assert_eq!(key, index == 0, "{label}: layer {layer} frame {index}");
                    streams[layer].extend_from_slice(&outs[layer]);
                }
            }
            for (layer, stream) in streams.iter().enumerate() {
                assert_eq!(units(stream)[..3], [7, 8, 5], "{label}: layer {layer}");
                let size = LAYERS[layer].0;
                let Some(rgb) = decode(stream, size) else {
                    eprintln!("no ffmpeg: {label} not decoded");
                    continue;
                };
                for (quarter, [b, g, r]) in QUARTERS.iter().enumerate() {
                    let (x, y) = [(1, 1), (3, 1), (3, 3), (1, 3)][quarter];
                    let at = ((y * size.1 / 4) * size.0 + x * size.0 / 4) as usize * 3;
                    for (shown, wanted) in rgb[at..at + 3].iter().zip([r, g, b]) {
                        assert!(
                            shown.abs_diff(*wanted) <= 16,
                            "{label}: layer {layer} quarter {quarter}"
                        );
                    }
                }
            }
            // Only the middle layer wanted: the others encode nothing.
            let encoded = encoder
                .encode_shared(&picture, &[false, true, false], &[false; 3], &mut outs)
                .unwrap();
            assert_eq!(encoded, [None, Some(false), None], "{label}");
            // The self-view, from the same upload.
            let size = (width / 4, height / 4);
            let mut shown = Vec::new();
            let mut take = |rgba: &[u8]| shown = rgba.to_vec();
            encoder.preview_uploaded(size, &mut take).unwrap();
            test_screen::assert_quarters_rgba(&shown, size, &label);
            let api = match engine.api {
                Api::Vulkan => "Vulkan",
                Api::Vaapi => "VA-API",
            };
            eprintln!("{label}: {api} layers encoded, colours right");
        }
    }
}
