//! Simulcast through Vulkan Video: an encoder for each layer, all on one
//! device, so a picture in shared memory is copied to the GPU once and each
//! layer's convert pass scales it from that copy to the layer's size.

use anyhow::{Result, bail};

use super::encoder::VulkanEncoder;
use crate::{HwEncoder, VideoCodec, frame::Shared, linux::nodes::RenderNode};

/// The layers' encoders, largest first. The first keeps the upload, and
/// reads the self-view back from it.
pub struct VulkanLayers {
    encoders: Vec<VulkanEncoder>,
}

impl VulkanLayers {
    /// An encoder of `codec` on `node` for each of `layers`, `(size, kbps)`
    /// largest first, at `fps`.
    pub fn new(
        node: &RenderNode,
        codec: VideoCodec,
        layers: &[((u32, u32), u32)],
        fps: u32,
    ) -> Result<Self> {
        let Some(&(size, kbps)) = layers.first() else {
            bail!("no layers to encode");
        };
        let first = VulkanEncoder::new(node, codec, size, fps, kbps)?;
        let mut encoders = Vec::with_capacity(layers.len());
        for &(size, kbps) in &layers[1..] {
            encoders.push(first.beside(size, fps, kbps)?);
        }
        encoders.insert(0, first);
        Ok(Self { encoders })
    }

    pub fn engine(&self) -> &str {
        self.encoders[0].engine()
    }

    /// Each layer's size.
    pub fn sizes(&self) -> Vec<(u32, u32)> {
        self.encoders.iter().map(VulkanEncoder::size).collect()
    }

    /// Uploads `picture` once and encodes it into each layer `wanted` says,
    /// a keyframe where `keyframes` asks: each layer's frame into its
    /// `outs`, and whether it's a keyframe; `None` for a layer not wanted.
    /// The picture is uploaded even when no layer is, for the self-view.
    pub fn encode_shared(
        &mut self,
        picture: &Shared<'_>,
        wanted: &[bool],
        keyframes: &[bool],
        outs: &mut [Vec<u8>],
    ) -> Result<Vec<Option<bool>>> {
        let first = &mut self.encoders[0];
        first.upload(picture)?;
        let upload = first.take_upload();
        let mut encoded = Vec::with_capacity(self.encoders.len());
        let mut failed = None;
        for (layer, encoder) in self.encoders.iter_mut().enumerate() {
            let (Some(upload), true) = (&upload, wanted.get(layer).copied().unwrap_or(false))
            else {
                encoded.push(None);
                continue;
            };
            let keyframe = keyframes.get(layer).copied().unwrap_or(false);
            match encoder.encode_uploaded(upload, keyframe, &mut outs[layer]) {
                Ok(key) => encoded.push(Some(key)),
                Err(error) => {
                    encoded.push(None);
                    failed.get_or_insert(error);
                }
            }
        }
        self.encoders[0].give_upload(upload);
        match failed {
            Some(error) if encoded.iter().all(Option::is_none) => Err(error),
            Some(error) => {
                tracing::debug!(error = format!("{error:#}"), "a layer failed a picture");
                Ok(encoded)
            }
            None => Ok(encoded),
        }
    }

    /// Hands `take` the picture uploaded last, scaled to `size`, as RGBA
    /// rows: a camera's self-view.
    pub fn preview_uploaded(
        &mut self,
        size: (u32, u32),
        take: &mut dyn FnMut(&[u8]),
    ) -> Result<()> {
        self.encoders[0].preview_uploaded(size, take)
    }

    /// Sets `layer`'s bitrate from its next frame.
    pub fn set_bitrate(&mut self, layer: usize, kbps: u32) {
        if let Some(encoder) = self.encoders.get_mut(layer) {
            encoder.set_bitrate(kbps);
        }
    }
}
