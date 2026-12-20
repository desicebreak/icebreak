//! Encoding a capture's DMA-BUF on each GPU that encodes: a 320×180 BGRx
//! picture in four colours, exported by VA-API as a compositor would share
//! it, converted, scaled and encoded, then decoded again on the same GPU.

use std::sync::Arc;

use cros_codecs::libva::{self, Image, UsageHint};

use super::*;
use crate::{
    GpuFrame, HwEncoder,
    frame::{DRM_FORMAT_XRGB8888, DmabufFrame, Hold},
};

pub(super) const WIDTH: u32 = 320;
pub(super) const HEIGHT: u32 = 180;

/// The picture's quarters, clockwise from the top left, as B, G, R.
const QUARTERS: [[u8; 3]; 4] = [[0, 0, 255], [0, 255, 0], [255, 0, 0], [255, 255, 255]];

/// Their Y, U and V in BT.709 of video's range.
const YUV: [[u8; 3]; 4] = [
    [63, 102, 240],
    [173, 42, 26],
    [32, 240, 118],
    [235, 128, 128],
];

/// Which quarter `x`, `y` of a `width` by `height` picture is in.
fn quarter(x: u32, y: u32, width: u32, height: u32) -> usize {
    match (x < width / 2, y < height / 2) {
        (true, true) => 0,
        (false, true) => 1,
        (false, false) => 2,
        (true, false) => 3,
    }
}

/// A BGRx picture in four colours, in a surface VA-API made and exported as
/// a DMA-BUF of one plane.
pub(super) fn captured(
    display: &Rc<Display>,
) -> (libva::Surface<()>, Arc<crate::frame::DmabufBuffer>) {
    let surface = display
        .create_surfaces(
            libva::VA_RT_FORMAT_RGB32,
            Some(libva::VA_FOURCC_BGRX),
            WIDTH,
            HEIGHT,
            Some(UsageHint::USAGE_HINT_EXPORT | UsageHint::USAGE_HINT_VPP_READ),
            vec![()],
        )
        .unwrap()
        .pop()
        .unwrap();
    let format = display
        .query_image_formats()
        .unwrap()
        .into_iter()
        .find(|format| format.fourcc == libva::VA_FOURCC_BGRX)
        .unwrap();
    {
        let mut image =
            Image::create_from(&surface, format, (WIDTH, HEIGHT), (WIDTH, HEIGHT)).unwrap();
        let (pitch, offset) = (image.image().pitches[0], image.image().offsets[0]);
        let bytes = image.as_mut();
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let at = (offset + y * pitch + x * 4) as usize;
                let [b, g, r] = QUARTERS[quarter(x, y, WIDTH, HEIGHT)];
                bytes[at..at + 4].copy_from_slice(&[b, g, r, 255]);
            }
        }
    }
    surface.sync().unwrap();
    let prime = surface.export_prime().unwrap();
    let layer = &prime.layers[0];
    let object = &prime.objects[usize::from(layer.object_index[0])];
    assert_eq!(layer.drm_format, DRM_FORMAT_XRGB8888);
    let buffer = crate::frame::DmabufBuffer {
        id: 1,
        fourcc: layer.drm_format,
        modifier: object.drm_format_modifier,
        width: WIDTH,
        height: HEIGHT,
        planes: vec![crate::frame::DmabufPlane {
            fd: object.fd.try_clone().unwrap(),
            offset: layer.offset[0],
            stride: layer.pitch[0],
        }],
    };
    (surface, Arc::new(buffer))
}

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
        let (_source, buffer) = captured(&display);
        let mut encoder = VaapiEncoder::new(&node, codec, size, 30, 2000).unwrap();
        let mut decoder = VaapiDecoder::new(&node, codec, &[]).unwrap();
        let (mut out, mut newest) = (Vec::new(), None);
        for index in 0..10 {
            let frame = GpuFrame::Dmabuf(DmabufFrame {
                buffer: buffer.clone(),
                orientation: Orientation::default(),
                hold: Hold::none(),
            });
            let keyframe = encoder.encode(&frame, index % 5 == 0, &mut out).unwrap();
            assert!(
                !out.is_empty(),
                "{codec:?} frame {index} on {}",
                node.label()
            );
            assert_eq!(keyframe, index % 5 == 0, "{codec:?} frame {index}");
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
