//! Encoding the test screen in each codec Vulkan Video encodes on each GPU, from
//! a picture made on each GPU: its own, in a tiling it imports, and
//! another's, in rows, unless an integrated GPU would read a discrete one's
//! memory. ffmpeg, where it's installed, decodes the stream to
//! check the picture's colours, as a viewer shows them.

use std::io::Write as _;

use super::*;
use crate::{
    GpuFrame, HwEncoder,
    frame::{
        DRM_FORMAT_MOD_LINEAR, DRM_FORMAT_NV12, DRM_FORMAT_XRGB8888, DRM_FORMAT_YUV420,
        DRM_FORMAT_YUYV, DmabufFrame, Hold, Orientation, Shared,
    },
    linux::{
        nodes::render_nodes,
        test_screen::{self, HEIGHT, QUARTERS, WIDTH},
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

/// ffmpeg's first picture of a `codec` `stream` of `frames`, as RGB rows, if
/// ffmpeg is installed; every one of them has to decode, those from the
/// keyframe in the middle too.
fn decode(codec: VideoCodec, stream: &[u8], frames: usize) -> Option<(u32, u32, Vec<u8>)> {
    let format = match codec {
        VideoCodec::H265 => "hevc",
        VideoCodec::Av1 => "obu",
        _ => "h264",
    };
    let mut ffmpeg = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-f", format, "-i", "pipe:0"])
        .args(["-fps_mode", "passthrough"])
        .args(["-f", "rawvideo", "-pix_fmt", "rgb24", "pipe:1"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .ok()?;
    // Written from a thread of its own, as ffmpeg's pictures fill the pipe
    // back before it has read the whole stream.
    let mut input = ffmpeg.stdin.take()?;
    let stream = stream.to_vec();
    let written = std::thread::spawn(move || input.write_all(&stream));
    let output = ffmpeg.wait_with_output().ok()?;
    written.join().ok()?.ok()?;
    assert!(output.status.success(), "ffmpeg didn't decode the stream");
    // Pictures of the stream's size, not the size it was coded at.
    let picture = (WIDTH * HEIGHT * 3) as usize;
    assert_eq!(output.stdout.len(), frames * picture, "{codec:?}");
    let mut first = output.stdout;
    first.truncate(picture);
    Some((WIDTH, HEIGHT, first))
}

/// The types of the units `codec`'s `stream` starts with: NAL unit types
/// after start codes, or OBU types.
fn units(codec: VideoCodec, stream: &[u8]) -> Vec<u8> {
    match codec {
        VideoCodec::Av1 => {
            let mut types = Vec::new();
            let mut rest = stream;
            while let [header, after @ ..] = rest {
                let (mut size, mut used) = (0usize, 0);
                while let Some(&byte) = after.get(used) {
                    size |= usize::from(byte & 0x7f) << (7 * used);
                    used += 1;
                    if byte & 0x80 == 0 {
                        break;
                    }
                }
                types.push((header >> 3) & 0xf);
                rest = after.get(used + size..).unwrap_or_default();
            }
            types
        }
        _ => stream
            .windows(4)
            .filter(|start| start[..3] == [0, 0, 1])
            .map(|start| match codec {
                VideoCodec::H265 => (start[3] >> 1) & 0x3f,
                _ => start[3] & 0x1f,
            })
            .collect(),
    }
}

/// Encodes ten frames of `codec` from `picture`, keyframes at the first and
/// sixth, and checks them.
fn encode_from(node: &RenderNode, codec: VideoCodec, picture: &TestPicture, label: &str) {
    encode_each(node, codec, label, |encoder, keyframe, out| {
        let frame = GpuFrame::Dmabuf(DmabufFrame {
            buffer: picture.buffer.clone(),
            orientation: Orientation::default(),
            hold: Hold::none(),
        });
        encoder.encode(&frame, keyframe, out)
    });
}

/// Encodes ten frames of `codec` through `encode`, keyframes at the first
/// and sixth, and checks them.
fn encode_each(
    node: &RenderNode,
    codec: VideoCodec,
    label: &str,
    mut encode: impl FnMut(&mut VulkanEncoder, bool, &mut Vec<u8>) -> Result<bool>,
) {
    let mut encoder = VulkanEncoder::new(node, codec, (WIDTH, HEIGHT), 30, 2000).unwrap();
    let (mut out, mut stream) = (Vec::new(), Vec::new());
    for index in 0..10 {
        let keyframe = encode(&mut encoder, index % 5 == 0, &mut out)
            .unwrap_or_else(|error| panic!("{label}: frame {index}: {error:#}"));
        assert_eq!(keyframe, index % 5 == 0, "{label}: frame {index}");
        assert!(!out.is_empty(), "{label}: frame {index}");
        if codec == VideoCodec::Av1 {
            // A temporal delimiter starts each temporal unit in a file,
            // where RTP leaves them out.
            stream.extend_from_slice(&[0x12, 0]);
        }
        stream.extend_from_slice(&out);
    }
    // A keyframe starts with its parameter sets or sequence header, then
    // the picture.
    let units = units(codec, &stream);
    match codec {
        VideoCodec::H265 => {
            assert_eq!(units[..3], [32, 33, 34], "{label}");
            assert!(matches!(units[3], 19 | 20), "{label}: {units:?}");
        }
        VideoCodec::Av1 => {
            assert_eq!(units[..2], [2, 1], "{label}");
            assert!(matches!(units[2], 3 | 6), "{label}: {units:?}");
        }
        _ => assert_eq!(units[..3], [7, 8, 5], "{label}"),
    }
    let Some((width, height, rgb)) = decode(codec, &stream, 10) else {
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
    eprintln!("{label}: decoded, colours right");
}

#[test]
fn encodes_each_codec_from_each_gpu() {
    let nodes = render_nodes();
    for node in &nodes {
        let encodes = match probe(node) {
            Ok(encodes) => encodes,
            Err(error) => {
                eprintln!("{} doesn't encode through Vulkan: {error:#}", node.label());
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
            let picture = match TestPicture::new(source, &modifiers) {
                Ok(picture) => picture,
                Err(error) => {
                    eprintln!(
                        "{} from {}: no picture: {error:#}",
                        node.label(),
                        source.label()
                    );
                    continue;
                }
            };
            for &codec in &encodes.codecs {
                let label = format!("{codec:?} on {} from {}", node.label(), source.label());
                encode_from(node, codec, &picture, &label);
            }
        }
    }
}

/// A camera's pictures, in shared memory as PipeWire hands them over, YUY2
/// and NV12, encoded on each GPU in each codec.
#[test]
fn encodes_a_cameras_pictures_on_each_gpu() {
    for node in &render_nodes() {
        let Ok(encodes) = probe(node) else {
            continue;
        };
        for (fourcc, name) in [
            (DRM_FORMAT_YUYV, "YUY2"),
            (DRM_FORMAT_NV12, "NV12"),
            (DRM_FORMAT_YUV420, "I420"),
        ] {
            let (bytes, stride) = test_screen::filmed(fourcc, WIDTH, HEIGHT);
            let picture = Shared {
                fourcc,
                width: WIDTH,
                height: HEIGHT,
                stride,
                bytes: &bytes,
            };
            for &codec in &encodes.codecs {
                let label = format!("{codec:?} on {} from {name}", node.label());
                encode_each(node, codec, &label, |encoder, keyframe, out| {
                    encoder.encode_shared(&picture, keyframe, out)
                });
            }
            // The self-view: the last picture, scaled down on the GPU.
            let mut encoder =
                VulkanEncoder::new(node, encodes.codecs[0], (WIDTH, HEIGHT), 30, 2000).unwrap();
            encoder
                .encode_shared(&picture, true, &mut Vec::new())
                .unwrap();
            let size = (WIDTH / 2, HEIGHT / 2);
            let mut shown = Vec::new();
            let mut take = |rgba: &[u8]| shown = rgba.to_vec();
            encoder.preview_uploaded(size, &mut take).unwrap();
            let label = format!("{name}'s self-view on {}", node.label());
            test_screen::assert_quarters_rgba(&shown, size, &label);
        }
    }
}
