//! The test picture as VA-API makes it: a surface exported as a DMA-BUF.

use std::{rc::Rc, sync::Arc};

use libva::{self, Display, Image, UsageHint};

use super::{HEIGHT, QUARTERS, WIDTH, quarter};
use crate::frame::{Color, DRM_FORMAT_XRGB8888, DmabufBuffer, DmabufPlane};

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
        width: WIDTH,
        height: HEIGHT,
        color: Color::SRGB,
        planes: vec![DmabufPlane {
            fd: object.fd.try_clone().unwrap(),
            offset: layer.offset[0],
            stride: layer.pitch[0],
            modifier: object.drm_format_modifier,
        }],
    };
    (surface, Arc::new(buffer))
}
