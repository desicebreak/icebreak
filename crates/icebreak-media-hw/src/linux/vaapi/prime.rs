//! A captured DMA-BUF as a VA surface, for VA-API to read: each plane's
//! file, offset, pitch and the buffer's modifier, handed to the driver as
//! a DRM PRIME descriptor. Nothing is copied.

use std::{
    os::fd::{AsRawFd, OwnedFd},
    rc::Rc,
};

use anyhow::{Context, Result, bail};
use cros_codecs::libva::{
    self, Display, ExternalBufferDescriptor, MemoryType, Surface, UsageHint,
    VADRMPRIMESurfaceDescriptor, VADRMPRIMESurfaceDescriptorLayer,
    VADRMPRIMESurfaceDescriptorObject,
};

use crate::frame::{
    DRM_FORMAT_ABGR8888, DRM_FORMAT_ARGB8888, DRM_FORMAT_MOD_LINEAR, DRM_FORMAT_XBGR8888,
    DRM_FORMAT_XRGB8888, DmabufBuffer,
};

/// VA-API's name for a DRM RGB format, which a surface of it is made in.
pub(super) fn va_fourcc(drm: u32) -> Option<u32> {
    Some(match drm {
        DRM_FORMAT_XRGB8888 => libva::VA_FOURCC_BGRX,
        DRM_FORMAT_ARGB8888 => libva::VA_FOURCC_BGRA,
        DRM_FORMAT_XBGR8888 => libva::VA_FOURCC_RGBX,
        DRM_FORMAT_ABGR8888 => libva::VA_FOURCC_RGBA,
        _ => return None,
    })
}

/// The formats a capture may hand the encoder, as DRM names them.
pub const CAPTURED_FORMATS: [u32; 4] = [
    DRM_FORMAT_XRGB8888,
    DRM_FORMAT_ARGB8888,
    DRM_FORMAT_XBGR8888,
    DRM_FORMAT_ABGR8888,
];

/// Intel's tilings of one plane, which its media driver reads: Y, X, and
/// rows. A compression modifier adds a plane, and isn't offered.
const INTEL_MODIFIERS: [u64; 3] = [(1 << 56) | 2, (1 << 56) | 1, DRM_FORMAT_MOD_LINEAR];

/// The formats a capture may hand the encoder on `display`, each in the
/// modifiers its driver imports a single plane in. Other drivers than
/// Intel's are offered rows only, which every GPU reads.
pub fn capture_formats(display: &Display) -> Vec<(u32, Vec<u64>)> {
    let intel = display
        .query_vendor_string()
        .is_ok_and(|vendor| vendor.contains("Intel"));
    let modifiers = if intel {
        INTEL_MODIFIERS.to_vec()
    } else {
        vec![DRM_FORMAT_MOD_LINEAR]
    };
    CAPTURED_FORMATS
        .iter()
        .map(|&fourcc| (fourcc, modifiers.clone()))
        .collect()
}

/// One RGB plane's memory, as the driver imports it.
pub struct Prime {
    fd: OwnedFd,
    size: u32,
    fourcc: u32,
    drm_format: u32,
    modifier: u64,
    offset: u32,
    pitch: u32,
    width: u32,
    height: u32,
}

impl ExternalBufferDescriptor for Prime {
    const MEMORY_TYPE: MemoryType = MemoryType::DrmPrime2;
    type DescriptorAttribute = VADRMPRIMESurfaceDescriptor;

    fn va_surface_attribute(&mut self) -> VADRMPRIMESurfaceDescriptor {
        let mut objects = [VADRMPRIMESurfaceDescriptorObject::default(); 4];
        objects[0] = VADRMPRIMESurfaceDescriptorObject {
            fd: self.fd.as_raw_fd(),
            size: self.size,
            drm_format_modifier: self.modifier,
        };
        let mut layers = [VADRMPRIMESurfaceDescriptorLayer::default(); 4];
        layers[0] = VADRMPRIMESurfaceDescriptorLayer {
            drm_format: self.drm_format,
            num_planes: 1,
            object_index: [0; 4],
            offset: [self.offset, 0, 0, 0],
            pitch: [self.pitch, 0, 0, 0],
        };
        VADRMPRIMESurfaceDescriptor {
            fourcc: self.fourcc,
            width: self.width,
            height: self.height,
            num_objects: 1,
            objects,
            num_layers: 1,
            layers,
        }
    }
}

/// Imports `buffer`, one plane of 32-bit RGB, as a surface VA-API reads.
pub fn import(display: &Rc<Display>, buffer: &DmabufBuffer) -> Result<Surface<Prime>> {
    let Some(fourcc) = va_fourcc(buffer.fourcc) else {
        bail!(
            "VA-API doesn't take captures in format {:#x}",
            buffer.fourcc
        );
    };
    let [plane] = buffer.planes.as_slice() else {
        bail!("a capture in {} planes, not one", buffer.planes.len());
    };
    let fd = plane.fd.try_clone()?;
    let size = rustix::fs::seek(&fd, rustix::fs::SeekFrom::End(0))
        .context("couldn't size the capture's DMA-BUF")?;
    let prime = Prime {
        fd,
        size: u32::try_from(size).context("a DMA-BUF over 4 GiB")?,
        fourcc,
        drm_format: buffer.fourcc,
        modifier: buffer.modifier(),
        offset: plane.offset,
        pitch: plane.stride,
        width: buffer.width,
        height: buffer.height,
    };
    display
        .create_surfaces(
            libva::VA_RT_FORMAT_RGB32,
            Some(fourcc),
            buffer.width,
            buffer.height,
            Some(UsageHint::USAGE_HINT_VPP_READ),
            vec![prime],
        )
        .context("VA-API didn't import the capture's DMA-BUF")?
        .pop()
        .context("VA-API didn't import the capture's DMA-BUF")
}
