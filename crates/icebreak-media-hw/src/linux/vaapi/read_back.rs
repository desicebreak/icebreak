//! A decoded picture's planes read back through VA-API, for tests to hold
//! against FFmpeg's software decode of the same recording.

use libva::{Display, Surface, VA_FOURCC_NV12, VA_FOURCC_P010};

use crate::frame::DRM_FORMAT_NV12;

/// The `width` by `height` shown pixels of `surface`, as NV12 or, for a
/// deeper picture, P010, hashed with FNV-1a 64.
pub(super) fn hash<D: libva::SurfaceMemoryDescriptor>(
    display: &Display,
    surface: &Surface<D>,
    fourcc: u32,
    width: usize,
    height: usize,
) -> u64 {
    let (fourcc, bytes_across) = if fourcc == DRM_FORMAT_NV12 {
        (VA_FOURCC_NV12, width)
    } else {
        (VA_FOURCC_P010, width * 2)
    };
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
