//! Encoding the test screen through Vulkan Video on each GPU that does, from
//! a picture made on each GPU: its own, in a tiling it imports, and
//! another's, in rows, unless an integrated GPU would read a discrete one's
//! memory. ffmpeg, where it's installed, decodes the stream to
//! check the picture's colours, as a viewer shows them.

use std::io::Write as _;

use super::*;
use crate::{
    GpuFrame, HwEncoder,
    frame::{DRM_FORMAT_MOD_LINEAR, DRM_FORMAT_XRGB8888, DmabufFrame, Hold, Orientation},
    linux::{
        nodes::render_nodes,
        test_screen::{HEIGHT, QUARTERS, WIDTH},
    },
};

/// The modifiers `encodes` imports XRGB8888 in, of those `source` makes.
fn modifiers(encodes: &Encodes, same: bool) -> Vec<u64> {
    encodes
        .formats
        .iter()
        .filter(|(fourcc, _)| *fourcc == DRM_FORMAT_XRGB8888)
        .flat_map(|(_, modifiers)| modifiers.iter().copied())
        .filter(|&modifier| same || modifier == DRM_FORMAT_MOD_LINEAR)
        .collect()
}

/// ffmpeg's first picture of an H264 `stream`, as RGB rows, if ffmpeg is
/// installed.
fn decode(stream: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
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
    Some((WIDTH, HEIGHT, output.stdout))
}

/// Encodes ten frames, keyframes at the first and sixth, and checks them.
fn encode_from(node: &RenderNode, picture: &TestPicture, label: &str) {
    let mut encoder =
        VulkanEncoder::new(node, VideoCodec::H264, (WIDTH, HEIGHT), 30, 2000).unwrap();
    let (mut out, mut stream) = (Vec::new(), Vec::new());
    for index in 0..10 {
        let frame = GpuFrame::Dmabuf(DmabufFrame {
            buffer: picture.buffer.clone(),
            orientation: Orientation::default(),
            hold: Hold::none(),
        });
        let keyframe = encoder
            .encode(&frame, index % 5 == 0, &mut out)
            .unwrap_or_else(|error| panic!("{label}: frame {index}: {error:#}"));
        assert_eq!(keyframe, index % 5 == 0, "{label}: frame {index}");
        assert!(!out.is_empty(), "{label}: frame {index}");
        stream.extend_from_slice(&out);
    }
    // A keyframe starts with its parameter sets, then the IDR slice.
    let units: Vec<u8> = stream
        .windows(4)
        .filter(|start| start[..3] == [0, 0, 1])
        .map(|start| start[3] & 0x1f)
        .collect();
    assert_eq!(units[..3], [7, 8, 5], "{label}");
    let Some((width, height, rgb)) = decode(&stream) else {
        eprintln!("no ffmpeg: {label} not decoded");
        return;
    };
    for (quarter, [b, g, r]) in QUARTERS.iter().enumerate() {
        let (x, y) = [(1, 1), (3, 1), (3, 3), (1, 3)][quarter];
        let at = ((y * height / 4) * width + x * width / 4) as usize * 3;
        let shown = &rgb[at..at + 3];
        for (shown, wanted) in shown.iter().zip([r, g, b]) {
            assert!(
                shown.abs_diff(*wanted) <= 16,
                "{label}: quarter {quarter} is {shown:?}, not {:?}",
                [r, g, b]
            );
        }
    }
}

#[test]
fn encodes_h264_from_each_gpu() {
    let nodes = render_nodes();
    for node in &nodes {
        let encodes = match probe(node) {
            Ok(encodes) if encodes.codecs.contains(&VideoCodec::H264) => encodes,
            found => {
                eprintln!(
                    "{} doesn't encode H264 through Vulkan: {:?}",
                    node.label(),
                    found.err()
                );
                continue;
            }
        };
        for source in &nodes {
            let same = source.path == node.path;
            if !same && integrated(node).unwrap() && !integrated(source).unwrap() {
                eprintln!("{} can't read what {} makes", node.label(), source.label());
                continue;
            }
            let modifiers = modifiers(&encodes, same);
            let label = format!("{} from {}", node.label(), source.label());
            match TestPicture::new(source, &modifiers) {
                Ok(picture) => encode_from(node, &picture, &label),
                Err(error) => eprintln!("{label}: no picture to encode: {error:#}"),
            }
        }
    }
}
