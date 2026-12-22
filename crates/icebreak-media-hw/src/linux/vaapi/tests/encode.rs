//! Encoding a capture's DMA-BUF on each GPU that encodes: a 320×180 BGRx
//! picture in four colours, exported by VA-API as a compositor would share
//! it, converted, scaled and encoded, then decoded again on the same GPU.

use libva::Image;

use super::*;
use crate::{
    GpuFrame, HwEncoder,
    frame::{
        DRM_FORMAT_NV12, DRM_FORMAT_XRGB8888, DRM_FORMAT_YUV420, DRM_FORMAT_YUYV, DmabufFrame,
        Hold, Shared,
    },
    linux::test_screen::{self, HEIGHT, QUARTERS, WIDTH, YUV, quarter},
};

/// The Y, U and V at `x`, `y` of the decoder's picture in buffer `id`.
fn yuv_at(decoder: &VaapiDecoder, id: u64, x: u32, y: u32) -> [u8; 3] {
    let (display, surface) = decoder.pool().surface(id).unwrap();
    let format = display
        .query_image_formats()
        .unwrap()
        .into_iter()
        .find(|format| format.fourcc == VA_FOURCC_NV12)
        .unwrap();
    let image = Image::create_from(surface, format, surface.size(), surface.size()).unwrap();
    let (va, bytes) = (image.image(), image.as_ref());
    let luma = va.offsets[0] + y * va.pitches[0] + x;
    let chroma = va.offsets[1] + (y / 2) * va.pitches[1] + (x / 2) * 2;
    [
        bytes[luma as usize],
        bytes[chroma as usize],
        bytes[chroma as usize + 1],
    ]
}

/// Encodes the picture ten times at `size`, a keyframe at the first and the
/// sixth, and checks the last picture decoded from the stream.
fn encodes(codec: VideoCodec, size: (u32, u32)) {
    for (node, capabilities) in gpus() {
        if !capabilities.has(codec, Direction::Encode) {
            eprintln!("{} doesn't encode {codec:?} in hardware", node.label());
            continue;
        }
        let display = open(&node).unwrap();
        let (_source, buffer) = test_screen::picture(&display);
        let mut encoder = VaapiEncoder::new(&node, codec, size, 30, 2000).unwrap();
        let mut decoder = VaapiDecoder::new(&node, codec, &[]).unwrap();
        let (mut out, mut newest) = (Vec::new(), None);
        for index in 0..10 {
            let frame = GpuFrame::Dmabuf(DmabufFrame {
                buffer: buffer.clone(),
                orientation: Orientation::default(),
                hold: Hold::none(),
            });
            if index == 3 {
                encoder.set_bitrate(1500);
            }
            let keyframe = encoder.encode(&frame, index % 5 == 0, &mut out).unwrap();
            assert!(
                !out.is_empty(),
                "{codec:?} frame {index} on {}",
                node.label()
            );
            assert_eq!(keyframe, index % 5 == 0, "{codec:?} frame {index}");
            assert_ne!(out.last(), Some(&0), "trailing CBR padding");
            if let Some(decoded) = decoder.decode(&out, Orientation::default()).unwrap() {
                assert_eq!((decoded.width, decoded.height), size);
                let crate::GpuFrame::Dmabuf(picture) = decoded.frame;
                newest = Some(picture);
            }
        }
        let picture = newest.expect("a picture decoded");
        assert_quarters(&decoder, picture.buffer.id, size);
    }
}

#[test]
fn encodes_h264_from_a_dmabuf() {
    encodes(VideoCodec::H264, (WIDTH, HEIGHT));
}

#[test]
fn encodes_h264_scaled_down() {
    encodes(VideoCodec::H264, (160, 90));
}

/// Checks each quarter of the decoder's picture in buffer `id`, `size`
/// large, has its colour.
pub(super) fn assert_quarters(decoder: &VaapiDecoder, id: u64, size: (u32, u32)) {
    for (index, expected) in YUV.iter().enumerate() {
        let (x, y) = [(1, 1), (3, 1), (3, 3), (1, 3)][index];
        let (x, y) = (size.0 * x / 4, size.1 * y / 4);
        let got = yuv_at(decoder, id, x, y);
        eprintln!("quarter {index} is {got:?}");
        for (got, expected) in got.iter().zip(expected) {
            assert!(
                got.abs_diff(*expected) <= 12,
                "quarter {index}: {got} for {expected}"
            );
        }
    }
}

#[test]
fn encodes_h264_from_shared_memory() {
    // Rows padded to 1344 bytes, as a compositor may share them.
    let stride = WIDTH * 4 + 64;
    let mut bytes = vec![0; (stride * HEIGHT) as usize];
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let at = (y * stride + x * 4) as usize;
            let [b, g, r] = QUARTERS[quarter(x, y, WIDTH, HEIGHT)];
            bytes[at..at + 4].copy_from_slice(&[b, g, r, 255]);
        }
    }
    let picture = Shared {
        fourcc: DRM_FORMAT_XRGB8888,
        width: WIDTH,
        height: HEIGHT,
        stride,
        bytes: &bytes,
    };
    for (node, capabilities) in gpus() {
        if !capabilities.has(VideoCodec::H264, Direction::Encode) {
            continue;
        }
        let mut encoder =
            VaapiEncoder::new(&node, VideoCodec::H264, (WIDTH, HEIGHT), 30, 2000).unwrap();
        let mut decoder = VaapiDecoder::new(&node, VideoCodec::H264, &[]).unwrap();
        let mut out = Vec::new();
        assert!(encoder.encode_shared(&picture, true, &mut out).unwrap());
        let decoded = decoder
            .decode(&out, Orientation::default())
            .unwrap()
            .expect("the keyframe decodes");
        let GpuFrame::Dmabuf(decoded) = decoded.frame;
        assert_quarters(&decoder, decoded.buffer.id, (WIDTH, HEIGHT));
    }
}

#[test]
fn encodes_h264_from_a_cameras_pictures() {
    for fourcc in [DRM_FORMAT_YUYV, DRM_FORMAT_NV12, DRM_FORMAT_YUV420] {
        let (bytes, stride) = test_screen::filmed(fourcc, WIDTH, HEIGHT);
        let picture = Shared {
            fourcc,
            width: WIDTH,
            height: HEIGHT,
            stride,
            bytes: &bytes,
        };
        for (node, capabilities) in gpus() {
            if !capabilities.has(VideoCodec::H264, Direction::Encode) {
                continue;
            }
            let mut encoder =
                VaapiEncoder::new(&node, VideoCodec::H264, (WIDTH, HEIGHT), 30, 2000).unwrap();
            let mut decoder = VaapiDecoder::new(&node, VideoCodec::H264, &[]).unwrap();
            let mut out = Vec::new();
            assert!(encoder.encode_shared(&picture, true, &mut out).unwrap());
            let decoded = decoder
                .decode(&out, Orientation::default())
                .unwrap()
                .expect("the keyframe decodes");
            let GpuFrame::Dmabuf(decoded) = decoded.frame;
            assert_quarters(&decoder, decoded.buffer.id, (WIDTH, HEIGHT));
            let size = (WIDTH / 2, HEIGHT / 2);
            let mut shown = Vec::new();
            let mut take = |rgba: &[u8]| shown = rgba.to_vec();
            encoder.preview_uploaded(size, &mut take).unwrap();
            let label = format!("{fourcc:#x}'s preview");
            test_screen::assert_quarters_rgba(&shown, size, &label);
        }
    }
}

/// VA-API can't tone map, so an HDR screen's picture isn't encoded as if it
/// were SDR: it fails and says why.
#[test]
fn an_hdr_picture_fails_and_says_why() {
    for (node, capabilities) in gpus() {
        if !capabilities.has(VideoCodec::H264, Direction::Encode) {
            continue;
        }
        let display = open(&node).unwrap();
        let (_source, buffer) = test_screen::picture(&display);
        let mut buffer = std::sync::Arc::into_inner(buffer).unwrap();
        buffer.color = crate::color::Color::pq(None);
        let frame = GpuFrame::Dmabuf(DmabufFrame {
            buffer: std::sync::Arc::new(buffer),
            orientation: Orientation::default(),
            hold: Hold::none(),
        });
        let mut encoder =
            VaapiEncoder::new(&node, VideoCodec::H264, (WIDTH, HEIGHT), 30, 2000).unwrap();
        let error = encoder
            .encode(&frame, true, &mut Vec::new())
            .expect_err("an HDR picture encoded");
        let error = format!("{error:#}");
        assert!(
            error.contains("can't tone map"),
            "{}: {error}",
            node.label()
        );
        eprintln!("{}: {error}", node.label());
    }
}
