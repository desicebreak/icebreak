//! A decoded or captured picture that stays in GPU memory: what a hardware
//! decoder hands the window and a capture hands a hardware encoder. Each
//! platform's kind is its own variant: DMA-BUFs on Linux, D3D11 textures on
//! Windows, AHardwareBuffers on Android, and later IOSurfaces on macOS.
//! Nothing here maps the pixels to the CPU.

#[cfg(target_os = "android")]
pub use crate::android::HardwareBufferFrame;
#[cfg(target_os = "linux")]
pub use linux::*;

/// A picture in GPU memory, and what keeps its memory from being written
/// again until whoever shows or encodes it lets go.
#[derive(Debug)]
#[non_exhaustive]
pub enum GpuFrame {
    #[cfg(target_os = "linux")]
    Dmabuf(DmabufFrame),
    #[cfg(target_os = "android")]
    HardwareBuffer(HardwareBufferFrame),
    #[cfg(d3d11va)]
    D3d11(crate::win::D3d11Frame),
}

/// How a picture is turned to stand upright: quarter turns clockwise, then
/// mirrored left to right. Discord sends a camera's orientation beside its
/// frames; the window turns the picture as it samples it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Orientation {
    pub turns: u8,
    pub flip: bool,
}

/// Keeps a picture's buffer from being written while it's shown, and gives
/// it back when dropped. A frame replaced before it's drawn is dropped
/// unread, which gives it back too.
pub struct Hold(Option<Box<dyn FnOnce() + Send>>);

impl Hold {
    pub fn new(release: impl FnOnce() + Send + 'static) -> Self {
        Self(Some(Box::new(release)))
    }

    /// Holds nothing: for a buffer whose producer reuses it on its own.
    pub fn none() -> Self {
        Self(None)
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        if let Some(release) = self.0.take() {
            release();
        }
    }
}

impl std::fmt::Debug for Hold {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(if self.0.is_some() {
            "Hold"
        } else {
            "Hold(none)"
        })
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::{os::fd::OwnedFd, sync::Arc};

    pub use super::Hold;
    use super::Orientation;
    pub use crate::color::Color;

    /// DRM's fourcc for NV12: a Y plane, then interleaved U and V at half
    /// size. What VA-API decodes 8-bit 4:2:0 video into.
    pub const DRM_FORMAT_NV12: u32 = u32::from_le_bytes(*b"NV12");
    /// DRM's fourcc for P010: NV12's layout at 10 bits a sample.
    pub const DRM_FORMAT_P010: u32 = u32::from_le_bytes(*b"P010");
    /// DRM's fourcc for YUYV: 4:2:2 packed into one plane, Y, U, Y, V for
    /// each two pixels. What most webcams film in.
    pub const DRM_FORMAT_YUYV: u32 = u32::from_le_bytes(*b"YUYV");
    /// DRM's fourcc for I420: a Y plane, then U and V planes at half size.
    pub const DRM_FORMAT_YUV420: u32 = u32::from_le_bytes(*b"YU12");
    /// DRM's 32-bit RGB formats, named by their order in a little-endian
    /// word: XRGB8888 is B, G, R, then an unused byte in memory. What a
    /// compositor shares a screen in.
    pub const DRM_FORMAT_XRGB8888: u32 = u32::from_le_bytes(*b"XR24");
    pub const DRM_FORMAT_ARGB8888: u32 = u32::from_le_bytes(*b"AR24");
    pub const DRM_FORMAT_XBGR8888: u32 = u32::from_le_bytes(*b"XB24");
    pub const DRM_FORMAT_ABGR8888: u32 = u32::from_le_bytes(*b"AB24");
    /// The same at 10 bits a channel and 2 unused, which an HDR or 10-bit
    /// screen is drawn in: XRGB2101010 has blue in the low bits.
    pub const DRM_FORMAT_XRGB2101010: u32 = u32::from_le_bytes(*b"XR30");
    pub const DRM_FORMAT_ARGB2101010: u32 = u32::from_le_bytes(*b"AR30");
    pub const DRM_FORMAT_XBGR2101010: u32 = u32::from_le_bytes(*b"XB30");
    pub const DRM_FORMAT_ABGR2101010: u32 = u32::from_le_bytes(*b"AB30");
    /// Rows of pixels one after another, untiled.
    pub const DRM_FORMAT_MOD_LINEAR: u64 = 0;
    /// A modifier no one may import by: Rune refuses it.
    pub const DRM_FORMAT_MOD_INVALID: u64 = 0x00ff_ffff_ffff_ffff;

    /// Where one plane of a [`DmabufBuffer`] is, in which file, and how
    /// it is laid out there: its explicit DRM modifier.
    #[derive(Debug)]
    pub struct DmabufPlane {
        pub fd: OwnedFd,
        pub offset: u32,
        pub stride: u32,
        pub modifier: u64,
    }

    /// One GPU buffer pictures are made in, again and again: exported once,
    /// and sent to the window once, which imports it once.
    #[derive(Debug)]
    pub struct DmabufBuffer {
        /// The producer's name for it, unique while it lives.
        pub id: u64,
        pub fourcc: u32,
        /// The picture's size in pixels; the buffer may be larger, as a
        /// decoder's coded size is.
        pub width: u32,
        pub height: u32,
        /// What its numbers mean. It holds for the buffer's life: a
        /// producer whose colours change makes new buffers.
        pub color: Color,
        pub planes: Vec<DmabufPlane>,
    }

    /// A picture in shared memory, from a compositor that gives no DMA-BUFs:
    /// rows of `stride` bytes in `bytes`, which an encoder copies to the GPU
    /// once.
    pub struct Shared<'a> {
        pub fourcc: u32,
        pub width: u32,
        pub height: u32,
        pub stride: u32,
        pub bytes: &'a [u8],
    }

    /// A finished picture in a buffer.
    #[derive(Debug)]
    pub struct DmabufFrame {
        pub buffer: Arc<DmabufBuffer>,
        pub orientation: Orientation,
        /// Dropping it gives the buffer back to its producer.
        pub hold: Hold,
    }

    impl DmabufBuffer {
        /// The first plane's modifier, which every plane shares but in
        /// the short pictures NVIDIA's VA-API driver decodes: it tiles
        /// their chroma in shorter blocks than their luma.
        pub fn modifier(&self) -> u64 {
            self.planes
                .first()
                .map_or(DRM_FORMAT_MOD_INVALID, |plane| plane.modifier)
        }

        /// Each plane's file again, as an importer that takes ownership of
        /// them wants; the buffer keeps its own.
        pub fn dup_planes(&self) -> std::io::Result<Vec<DmabufPlane>> {
            self.planes
                .iter()
                .map(|plane| {
                    Ok(DmabufPlane {
                        fd: plane.fd.try_clone()?,
                        offset: plane.offset,
                        stride: plane.stride,
                        modifier: plane.modifier,
                    })
                })
                .collect()
        }
    }
}
