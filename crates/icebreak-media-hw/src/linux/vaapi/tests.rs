//! These run on whatever GPUs the machine has, through the libva driver
//! `LIBVA_DRIVER_NAME` names (or libva picks), and pass quietly where no
//! driver opens: CI has no GPU. To test Intel's iHD on a machine whose
//! session names NVIDIA's driver, run them with `LIBVA_DRIVER_NAME=iHD`
//! and `LIBVA_DRIVERS_PATH` set to the driver's folder; see
//! docs/building.md.

use super::*;
use crate::{
    Direction, HwDecoder,
    fixtures::{recording, units},
    frame::Orientation,
    linux::nodes::render_nodes,
};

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
    }
}

/// How a decoded picture's planes are laid out.
#[derive(Clone, Copy)]
enum Layout {
    Nv12,
    P010,
}

/// The picture in buffer `id`, read back through VA-API: its shown
/// 320 by `height` rows of `layout`, hashed with FNV-1a 64.
fn hash_of(decoder: &VaapiDecoder, id: u64, height: usize, layout: Layout) -> u64 {
    let (fourcc, bytes_across) = match layout {
        Layout::Nv12 => (VA_FOURCC_NV12, 320),
        Layout::P010 => (libva::VA_FOURCC_P010, 640),
    };
    let (display, surface) = decoder.pool().surface(id).unwrap();
    let format = display
        .query_image_formats()
        .unwrap()
        .into_iter()
        .find(|format| format.fourcc == fourcc)
        .unwrap();
    let image = libva::Image::create_from(surface, format, surface.size(), surface.size()).unwrap();
    let (va, bytes) = (image.image(), image.as_ref());
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for (plane, rows) in [(0, height), (1, height / 2)] {
        for row in 0..rows {
            let start = va.offsets[plane] as usize + row * va.pitches[plane] as usize;
            for &byte in &bytes[start..start + bytes_across] {
                hash = (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
            }
        }
    }
    hash
}

/// Decodes a whole recording 320 by `height` on each GPU that decodes its codec,
/// into DMA-BUFs of the picture's size: a picture for each frame, as soon
/// as it's decoded. The last must be the recording's last, bit for bit:
/// `last` is the hash `hash_of` gives of FFmpeg's software decode of it.
fn decodes(codec: VideoCodec, height: u32, units: &[&[u8]], last: u64) {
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
            assert_eq!((decoded.width, decoded.height), (320, height), "{codec:?}");
            let crate::GpuFrame::Dmabuf(frame) = decoded.frame;
            assert_eq!(frame.buffer.fourcc, crate::frame::DRM_FORMAT_NV12);
            assert_eq!((frame.buffer.width, frame.buffer.height), (320, height));
            for plane in &frame.buffer.planes {
                assert_ne!(plane.modifier, crate::frame::DRM_FORMAT_MOD_INVALID);
            }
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
        let hash = hash_of(&decoder, newest, height as usize, Layout::Nv12);
        assert_eq!(hash, last, "{codec:?}: {hash:#x}");
    }
}

#[test]
fn decodes_h264_on_the_gpu() {
    let file = recording(VideoCodec::H264);
    decodes(
        VideoCodec::H264,
        180,
        &units(VideoCodec::H264, &file),
        0x2612_6229_2325_dcf0,
    );
}

#[test]
fn decodes_h265_on_the_gpu() {
    let file = recording(VideoCodec::H265);
    decodes(
        VideoCodec::H265,
        180,
        &units(VideoCodec::H265, &file),
        0x685e_92a1_2ba0_e8e6,
    );
}

#[test]
fn decodes_vp9_on_the_gpu() {
    let file = recording(VideoCodec::Vp9);
    decodes(
        VideoCodec::Vp9,
        180,
        &units(VideoCodec::Vp9, &file),
        0xe19c_3ec4_2001_d3f7,
    );
}

/// Only the few GPUs that decode VP8 in hardware run this; the rest say so
/// and pass. VP8's decoding is exact, so the hash is FFmpeg's.
#[test]
fn decodes_vp8_on_the_gpu() {
    let file = recording(VideoCodec::Vp8);
    decodes(
        VideoCodec::Vp8,
        180,
        &units(VideoCodec::Vp8, &file),
        0x1965_bed9_c275_ad5c,
    );
}

/// VP9 and AV1 streams may show a decoded picture again, in a buffer the
/// window can still hold.
#[test]
fn shows_a_held_picture_again() {
    let file = recording(VideoCodec::Vp9);
    let units = units(VideoCodec::Vp9, &file);
    for (node, capabilities) in gpus() {
        if !capabilities.has(VideoCodec::Vp9, Direction::Decode) {
            continue;
        }
        let mut decoder = VaapiDecoder::new(&node, VideoCodec::Vp9, &[]).unwrap();
        let mut decode = |unit: &[u8]| {
            let decoded = decoder.decode(unit, Orientation::default());
            let decoded = decoded.unwrap_or_else(|error| panic!("{error:#}"));
            let crate::GpuFrame::Dmabuf(frame) = decoded.expect("a picture").frame;
            frame
        };
        let held = decode(units[0]);
        // A VP9 frame header alone: show the picture in reference slot 0.
        let again = decode(&[0x88]);
        assert_eq!(held.buffer.id, again.buffer.id);
        drop(held);
        assert_eq!(decode(units[1]).buffer.width, 320);
    }
}

/// NVIDIA's driver tiles so short a picture's chroma in shorter blocks
/// than its luma: each plane goes to the window at its own modifier.
#[test]
fn decodes_a_short_picture_on_the_gpu() {
    let file = crate::fixtures::short_recording();
    decodes(
        VideoCodec::H264,
        128,
        &units(VideoCodec::H264, &file),
        0x21de_1c4b_9d3b_9dda,
    );
}

#[test]
fn decodes_av1_on_the_gpu() {
    const AV1_LAST: u64 = 0x6808_3602_0a42_c689;
    let file = recording(VideoCodec::Av1);
    let units = units(VideoCodec::Av1, &file);
    decodes(VideoCodec::Av1, 180, &units, AV1_LAST);
    // As DAVE leaves a frame: its last OBU without its size.
    let dave: Vec<Vec<u8>> = units
        .iter()
        .map(|unit| super::obus::without_last_size(unit))
        .collect();
    let dave: Vec<&[u8]> = dave.iter().map(Vec::as_slice).collect();
    decodes(VideoCodec::Av1, 180, &dave, AV1_LAST);
}

#[cfg(feature = "screencast")]
mod capture;
mod encode;
mod ten_bit;
