//! The encoder opened up for `examples/vulkan_encode.rs`, which measures its
//! settings: any of them set, a picture's upload apart from its encode, and
//! what the driver offers.

use std::time::Duration;

use anyhow::{Context as _, Result};
use vulkanalia::{
    prelude::v1_3::*,
    vk::{self, KhrVideoEncodeQueueExtensionInstanceCommands as _},
};

use super::{
    context::{Context, Want},
    encoder::VulkanEncoder,
    profile::{Profile, capabilities},
    settings::Settings,
};
use crate::{VideoCodec, frame::Shared, linux::nodes::RenderNode};

impl Settings {
    /// What a stream's encoder asks for, to change one of.
    pub fn stream() -> Self {
        Self::STREAM
    }
}

impl VulkanEncoder {
    /// [`VulkanEncoder::new`], with `settings` in place of a stream's.
    pub fn with_settings(
        node: &RenderNode,
        codec: VideoCodec,
        size: (u32, u32),
        fps: u32,
        kbps: u32,
        settings: Settings,
    ) -> Result<Self> {
        let context = Context::open(node, Want::Encode(Some(codec)))?;
        let engine = context.name.clone();
        Self::on(context, engine, codec, size, fps, kbps, settings)
    }

    /// Copies `picture` to the GPU, for [`Self::encode_loaded`].
    pub fn load(&mut self, picture: &Shared<'_>) -> Result<()> {
        self.upload(picture)
    }

    /// Converts and encodes what [`Self::load`] copied.
    pub fn encode_loaded(&mut self, keyframe: bool, out: &mut Vec<u8>) -> Result<bool> {
        let upload = self.take_upload().context("no picture was loaded")?;
        let encoded = self.encode_uploaded(&upload, keyframe, out);
        self.give_upload(Some(upload));
        encoded
    }

    /// How long ago the last picture's convert pass was done, so how long its
    /// encode took when asked as soon as it's back.
    pub fn since_converted(&self) -> Duration {
        self.converted
            .get()
            .map_or(Duration::ZERO, |converted| converted.elapsed())
    }
}

/// What `node`'s driver offers to encode `codec` with `settings`' hints: its
/// capabilities, then what it prefers at each quality level, a line each.
pub fn offered(node: &RenderNode, codec: VideoCodec, settings: Settings) -> Result<Vec<String>> {
    let context = Context::open(node, Want::Encode(Some(codec)))?;
    let profile = Profile::new(codec, &settings)?;
    // SAFETY: queries of the context's device, which is held here; each
    // output structure is chained and typed as the spec asks.
    unsafe {
        let found = capabilities(&context, &profile)?;
        let encode = found.encode;
        let mut lines = vec![format!(
            "{}: levels {}, rate control {:?}, layers {}, max {} bit/s",
            context.name,
            encode.max_quality_levels,
            encode.rate_control_modes,
            encode.max_rate_control_layers,
            encode.max_bitrate,
        )];
        for level in 0..encode.max_quality_levels {
            let info = vk::PhysicalDeviceVideoEncodeQualityLevelInfoKHR::builder()
                .video_profile(&profile.info)
                .quality_level(level);
            let mut h264 = vk::VideoEncodeH264QualityLevelPropertiesKHR::default();
            let mut h265 = vk::VideoEncodeH265QualityLevelPropertiesKHR::default();
            let mut av1 = vk::VideoEncodeAV1QualityLevelPropertiesKHR::default();
            let mut properties = vk::VideoEncodeQualityLevelPropertiesKHR {
                next: match codec {
                    VideoCodec::H265 => (&raw mut h265).cast(),
                    VideoCodec::Av1 => (&raw mut av1).cast(),
                    _ => (&raw mut h264).cast(),
                },
                ..Default::default()
            };
            context
                .vulkan
                .instance
                .get_physical_device_video_encode_quality_level_properties_khr(
                    context.physical,
                    &info,
                    &mut properties,
                )
                .context("Vulkan didn't describe the quality level")?;
            lines.push(format!(
                "level {level}: {:?}, {} layers",
                properties.preferred_rate_control_mode,
                properties.preferred_rate_control_layer_count,
            ));
            lines.push(match codec {
                VideoCodec::H265 => format!("  {h265:?}"),
                VideoCodec::Av1 => format!("  {av1:?}"),
                _ => format!("  {h264:?}"),
            });
        }
        Ok(lines)
    }
}
