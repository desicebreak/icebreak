//! Icebreak's video on the GPU: the hardware codecs, the probe of what each
//! GPU does, and the GPU buffers pictures stay in from the codec to the
//! window. AV1, H264 and H265 are only ever decoded and encoded in
//! hardware; a GPU that can't do one leaves that codec out of what Icebreak
//! declares, and video off when it can't do H264. Under Rune's CPU renderer
//! no video runs at all. See docs/client/video.md.
//!
//! One backend per OS API: VA-API on Linux and Direct3D 11 decoding on
//! Windows (both FFmpeg), Vulkan Video, and MediaCodec on Android; Media
//! Foundation, D3D12 and VideoToolbox are to come.
//! VideoToolbox are to come.

#[cfg(target_os = "android")]
pub mod android;
pub mod android_color;
mod codec;
pub mod color;
pub mod display;
#[cfg(any(test, feature = "fixtures"))]
pub mod fixtures;
pub mod frame;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(any(all(target_os = "linux", feature = "vaapi"), d3d11va, test))]
mod signal;
#[cfg(any(windows, test))]
pub mod slots;
mod traits;
#[cfg(windows)]
pub mod win;

#[cfg(d3d11va)]
use ffmpeg_src as _;

pub use codec::{Capabilities, Direction, Support, VideoCodec};
pub use frame::GpuFrame;
pub use traits::{Decoded, HwDecoder, HwEncoder};

/// What the GPU at `node` does in hardware, through the backends this build
/// has; nothing where none opens. Decoding counts only into pictures the
/// window imports, by its `(fourcc, modifier)` pairs in `importable`, when
/// it lists them.
#[cfg(all(target_os = "linux", feature = "vaapi"))]
pub fn probe(node: &linux::RenderNode, importable: &[(u32, u64)]) -> Capabilities {
    linux::vaapi::probe(node, importable).unwrap_or_else(|error| {
        tracing::info!(
            gpu = node.label(),
            error = format!("{error:#}"),
            "no hardware video"
        );
        Capabilities {
            gpu: node.label(),
            ..Capabilities::default()
        }
    })
}
