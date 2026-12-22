//! Encodes a capture's DMA-BUFs through Vulkan Video, on the GPU that holds
//! them: Vulkan imports each buffer, a compute pass turns its RGB into the
//! stream's NV12, scaled, and the GPU's encoder compresses that. Only the
//! bitstream reaches the CPU.
//!
//! NVIDIA's driver encodes H264, H265 and AV1 this way; Mesa's ANV offers
//! H264 and H265 on Intel only when `ANV_DEBUG=video-encode` asks for them.

mod av1;
mod codec;
mod context;
mod convert;
mod encoder;
mod formats;
mod h264;
mod h265;
#[cfg(all(test, feature = "vaapi"))]
pub(crate) mod hdr_tests;
mod import;
mod instance;
mod layers;
#[cfg(feature = "fixtures")]
mod measure;
mod memory;
#[cfg(all(any(test, feature = "fixtures"), feature = "vaapi"))]
mod picture;
mod preview;
mod profile;
mod record;
mod session;
mod settings;
#[cfg(all(test, feature = "vaapi"))]
mod tests;
mod upload;

use anyhow::Result;

pub use context::integrated;
pub use encoder::VulkanEncoder;
pub use instance::{Keep, keep};
pub use layers::VulkanLayers;
#[cfg(feature = "fixtures")]
pub use measure::offered;
#[cfg(all(any(test, feature = "fixtures"), feature = "vaapi"))]
pub use picture::TestPicture;
#[cfg(feature = "fixtures")]
pub use settings::Settings;

use crate::{VideoCodec, linux::nodes::RenderNode};

/// What a GPU's Vulkan driver encodes, best first, as the encoder here
/// drives it, and the capture formats it imports, `(fourcc, modifiers)`.
pub struct Encodes {
    pub codecs: Vec<VideoCodec>,
    pub formats: Vec<(u32, Vec<u64>)>,
}

/// What `node` encodes through Vulkan Video, asked of its driver without
/// making a device; an error where Vulkan has no device for the node or the
/// device has no video encode queue.
pub fn probe(node: &RenderNode) -> Result<Encodes> {
    context::encodes(node)
}
