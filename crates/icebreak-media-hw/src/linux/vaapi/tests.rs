//! These run on whatever GPUs the machine has, through the libva driver
//! `LIBVA_DRIVER_NAME` names (or libva picks), and pass quietly where no
//! driver opens: CI has no GPU. To test Intel's iHD on a machine whose
//! session names NVIDIA's driver, run them with `LIBVA_DRIVER_NAME=iHD`
//! and `LIBVA_DRIVERS_PATH` set to the driver's folder; see
//! docs/building.md.

use super::*;
use crate::{Direction, HwDecoder, frame::Orientation, linux::nodes::render_nodes};

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../testing/fixtures")
            .join(name),
    )
    .unwrap()
}

/// The access units of an Annex B recording, split before each delimiter
/// NAL unit, whose header byte is `delimiter`.
fn access_units(file: &[u8], delimiter: u8) -> Vec<&[u8]> {
    let starts: Vec<usize> = (0..file.len().saturating_sub(4))
        .filter(|&at| file[at..at + 5] == [0, 0, 0, 1, delimiter])
        .collect();
    starts
        .iter()
        .zip(starts.iter().skip(1).chain([&file.len()]))
        .map(|(&start, &end)| &file[start..end])
        .collect()
}

/// The temporal units of an AV1 recording of OBUs that each give their
/// size: each starts with a temporal delimiter (OBU type 2).
fn temporal_units(file: &[u8]) -> Vec<&[u8]> {
    let (mut units, mut start, mut at) = (vec![], 0, 0);
    while at < file.len() {
        let (mut size, mut used) = (0usize, 0);
        while file[at + 1 + used] & 0x80 != 0 {
            size |= usize::from(file[at + 1 + used] & 0x7f) << (7 * used);
            used += 1;
        }
        size |= usize::from(file[at + 1 + used]) << (7 * used);
        if at > start && (file[at] >> 3) & 0x0f == 2 {
            units.push(&file[start..at]);
            start = at;
        }
        at += 2 + used + size;
    }
    units.push(&file[start..]);
    units
}

/// Each node whose driver opens, with what it does. A driver named for
/// another GPU is skipped: NVIDIA's opens on any node, and decodes on its
/// own GPU whichever it was given.
fn gpus() -> Vec<(RenderNode, Capabilities)> {
    let named = std::env::var("LIBVA_DRIVER_NAME").ok();
    render_nodes()
        .into_iter()
        .filter(|node| {
            let mismatch = named
                .as_deref()
                .is_some_and(|named| node.va_driver() != Some(named));
            if mismatch {
                eprintln!(
                    "skipping {}: the session names another driver",
                    node.label()
                );
            }
            !mismatch
        })
        .filter_map(|node| match probe(&node, &[]) {
            Ok(capabilities) => Some((node, capabilities)),
            Err(error) => {
                eprintln!("skipping {}: {error:#}", node.label());
                None
            }
        })
        .collect()
}

#[test]
fn probes_each_gpu() {
    for (node, capabilities) in gpus() {
        eprintln!(
            "{}: decodes {:?}, encodes {:?}",
            node.label(),
            capabilities.codecs(Direction::Decode),
            capabilities.codecs(Direction::Encode)
        );
        assert_eq!(capabilities.gpu, node.label());
        assert!(!capabilities.has(VideoCodec::Vp8, Direction::Decode));
    }
}

/// The picture in buffer `id`, read back through VA-API: its shown
/// 320×180 rows of NV12, hashed with FNV-1a 64.
fn hash_of(decoder: &VaapiDecoder, id: u64) -> u64 {
    let (display, surface) = decoder.pool().surface(id).unwrap();
    let format = display
        .query_image_formats()
        .unwrap()
        .into_iter()
        .find(|format| format.fourcc == VA_FOURCC_NV12)
        .unwrap();
    let image = libva::Image::create_from(surface, format, surface.size(), surface.size()).unwrap();
    let (va, bytes) = (image.image(), image.as_ref());
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for (plane, rows) in [(0, 180), (1, 90)] {
        for row in 0..rows {
            let start = va.offsets[plane] as usize + row * va.pitches[plane] as usize;
            for &byte in &bytes[start..start + 320] {
                hash = (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
            }
        }
    }
    hash
}

/// Decodes a whole 320×180 recording on each GPU that decodes its codec,
/// into DMA-BUFs of the picture's size: a picture for each frame, as soon
/// as it's decoded. The last must be the recording's last, bit for bit:
/// `last` is the hash `hash_of` gives of FFmpeg's software decode of it.
fn decodes(codec: VideoCodec, units: &[&[u8]], last: u64) {
    for (node, capabilities) in gpus() {
        if !capabilities.has(codec, Direction::Decode) {
            eprintln!("{} doesn't decode {codec:?} in hardware", node.label());
            continue;
        }
        let mut decoder = VaapiDecoder::new(&node, codec, &[]).unwrap();
        let mut pictures = 0;
        let (mut buffers, mut newest) = (std::collections::HashSet::new(), 0);
        for unit in units {
            let decoded = decoder.decode(unit, Orientation::default());
            let Some(decoded) = decoded.unwrap_or_else(|error| panic!("{error:#}")) else {
                continue;
            };
            pictures += 1;
            assert_eq!((decoded.width, decoded.height), (320, 180), "{codec:?}");
            let crate::GpuFrame::Dmabuf(frame) = decoded.frame;
            assert_eq!(frame.buffer.fourcc, crate::frame::DRM_FORMAT_NV12);
            assert_eq!((frame.buffer.width, frame.buffer.height), (320, 180));
            assert_ne!(frame.buffer.modifier, crate::frame::DRM_FORMAT_MOD_INVALID);
            assert_eq!(frame.buffer.planes.len(), 2);
            buffers.insert(frame.buffer.id);
            newest = frame.buffer.id;
        }
        eprintln!(
            "{}: {pictures} {codec:?} pictures from {} units, in {} buffers",
            decoder.engine(),
            units.len(),
            buffers.len()
        );
        // The recordings start at a keyframe and don't reorder.
        assert_eq!(pictures, units.len(), "{codec:?}");
        // Pictures go back to the pool once dropped: a few buffers serve all.
        assert!(buffers.len() <= 16, "{} buffers", buffers.len());
        assert_eq!(
            hash_of(&decoder, newest),
            last,
            "{codec:?}: {:#x}",
            hash_of(&decoder, newest)
        );
    }
}

#[test]
fn decodes_h264_on_the_gpu() {
    let file = fixture("stream-h264.h264");
    decodes(
        VideoCodec::H264,
        &access_units(&file, 9),
        0x2612_6229_2325_dcf0,
    );
}

#[test]
fn decodes_h265_on_the_gpu() {
    let file = fixture("stream-h265.h265");
    decodes(
        VideoCodec::H265,
        &access_units(&file, 35 << 1),
        0x685e_92a1_2ba0_e8e6,
    );
}

#[test]
fn decodes_av1_on_the_gpu() {
    const AV1_LAST: u64 = 0x6808_3602_0a42_c689;
    let file = fixture("stream-av1.obu");
    let units = temporal_units(&file);
    decodes(VideoCodec::Av1, &units, AV1_LAST);
    // As DAVE leaves a frame: its last OBU without its size.
    let dave: Vec<Vec<u8>> = units
        .iter()
        .map(|unit| super::obus::without_last_size(unit))
        .collect();
    let dave: Vec<&[u8]> = dave.iter().map(Vec::as_slice).collect();
    decodes(VideoCodec::Av1, &dave, AV1_LAST);
}

#[test]
fn splits_the_recordings() {
    assert!(access_units(&fixture("stream-h264.h264"), 9).len() > 10);
    assert!(access_units(&fixture("stream-h265.h265"), 35 << 1).len() > 10);
    assert!(temporal_units(&fixture("stream-av1.obu")).len() > 10);
}
