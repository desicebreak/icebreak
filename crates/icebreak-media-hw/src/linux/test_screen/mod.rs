//! A screen for tests to capture, here and in other crates: a 320×180
//! BGRx picture in four colours that VA-API makes and exports as a
//! DMA-BUF, as a compositor shares one, and, with the `screencast`
//! feature, a PipeWire stream in this process that shares it as a
//! compositor does, and a PipeWire camera that films it in YUY2, NV12 or
//! I420.

use std::{rc::Rc, sync::Arc};

use cros_codecs::libva::{self, Display, Image, UsageHint};

use crate::frame::{DRM_FORMAT_XRGB8888, DmabufBuffer, DmabufPlane};

#[cfg(feature = "screencast")]
mod camera;
#[cfg(feature = "screencast")]
mod producer;
#[cfg(feature = "screencast")]
pub use camera::TestCamera;
#[cfg(feature = "screencast")]
pub use producer::{Producer, pipewire_runs};

pub const WIDTH: u32 = 320;
pub const HEIGHT: u32 = 180;

/// The picture's quarters, clockwise from the top left, as B, G, R.
pub const QUARTERS: [[u8; 3]; 4] = [[0, 0, 255], [0, 255, 0], [255, 0, 0], [255, 255, 255]];

/// Their Y, U and V in BT.601 of video's range, as the encoder takes them.
pub const YUV: [[u8; 3]; 4] = [
    [81, 90, 240],
    [145, 54, 34],
    [41, 240, 110],
    [235, 128, 128],
];

/// Which quarter `x`, `y` of a `width` by `height` picture is in.
pub fn quarter(x: u32, y: u32, width: u32, height: u32) -> usize {
    match (x < width / 2, y < height / 2) {
        (true, true) => 0,
        (false, true) => 1,
        (false, false) => 2,
        (true, false) => 3,
    }
}

/// The picture as a camera films it, in shared memory: YUYV, or NV12's or
/// I420's luma then its chroma, at a row length of `width` pixels, with
/// the stride.
pub fn filmed(fourcc: u32, width: u32, height: u32) -> (Vec<u8>, u32) {
    let at = |x, y| YUV[quarter(x, y, width, height)];
    if fourcc == crate::frame::DRM_FORMAT_YUYV {
        let stride = width * 2;
        let mut bytes = Vec::with_capacity((stride * height) as usize);
        for y in 0..height {
            for x in (0..width).step_by(2) {
                let ([y0, u, v], [y1, ..]) = (at(x, y), at(x + 1, y));
                bytes.extend_from_slice(&[y0, u, y1, v]);
            }
        }
        return (bytes, stride);
    }
    let mut bytes: Vec<u8> = (0..height)
        .flat_map(|y| (0..width).map(move |x| at(x, y)[0]))
        .collect();
    let halves = || {
        (0..height)
            .step_by(2)
            .flat_map(move |y| (0..width).step_by(2).map(move |x| at(x, y)))
    };
    if fourcc == crate::frame::DRM_FORMAT_YUV420 {
        bytes.extend(halves().map(|[_, u, _]| u));
        bytes.extend(halves().map(|[.., v]| v));
    } else {
        bytes.extend(halves().flat_map(|[_, u, v]| [u, v]));
    }
    (bytes, width)
}

/// Checks a preview's quarters are the test picture's colours.
pub fn assert_quarters_rgba(rgba: &[u8], (width, height): (u32, u32), label: &str) {
    assert_eq!(rgba.len(), (width * height * 4) as usize, "{label}");
    for (quarter, [b, g, r]) in QUARTERS.iter().enumerate() {
        let (x, y) = [(1, 1), (3, 1), (3, 3), (1, 3)][quarter];
        let at = ((y * height / 4) * width + x * width / 4) as usize * 4;
        for (shown, wanted) in rgba[at..at + 3].iter().zip([r, g, b]) {
            assert!(
                shown.abs_diff(*wanted) <= 16,
                "{label}: quarter {quarter} is {:?}, not {:?}",
                &rgba[at..at + 3],
                [r, g, b]
            );
        }
    }
}

/// A BGRx picture in four colours, in a surface VA-API made and exported as
/// a DMA-BUF of one plane.
pub fn picture(display: &Rc<Display>) -> (libva::Surface<()>, Arc<DmabufBuffer>) {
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
    let buffer = DmabufBuffer {
        id: 1,
        fourcc: layer.drm_format,
        modifier: object.drm_format_modifier,
        width: WIDTH,
        height: HEIGHT,
        planes: vec![DmabufPlane {
            fd: object.fd.try_clone().unwrap(),
            offset: layer.offset[0],
            stride: layer.pitch[0],
        }],
    };
    (surface, Arc::new(buffer))
}
