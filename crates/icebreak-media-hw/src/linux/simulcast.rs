//! Simulcast on a GPU: a camera's pictures encoded into several layers, each
//! picture copied to the GPU once and scaled there to each layer's size, as
//! a Matrix call sends a camera. The engines are a share's
//! ([`super::share::engines`]), tried in the same order; there is no
//! encoder on the CPU.

use anyhow::{Result, bail};

use crate::{
    VideoCodec,
    frame::Shared,
    linux::{
        share::{Api, Engine, probe},
        vaapi::VaapiLayers,
        vulkan::VulkanLayers,
    },
};

/// A layer: its size, and the bitrate it starts at in kbit/s.
pub type Layer = ((u32, u32), u32);

/// The layers' encoders, whichever engine made them.
pub enum LayeredEncoder {
    // Boxed as a share's encoders are.
    Vulkan(Box<VulkanLayers>),
    Vaapi(Box<VaapiLayers>),
}

impl LayeredEncoder {
    /// Such as `Vulkan Video (renderD129, NVIDIA GeForce RTX 4090)`.
    pub fn engine(&self) -> &str {
        match self {
            Self::Vulkan(layers) => layers.engine(),
            Self::Vaapi(layers) => layers.engine(),
        }
    }

    /// Each layer's size, largest first.
    pub fn sizes(&self) -> Vec<(u32, u32)> {
        match self {
            Self::Vulkan(layers) => layers.sizes(),
            Self::Vaapi(layers) => layers.sizes(),
        }
    }

    /// Copies `picture` to the GPU once and encodes it into each layer
    /// `wanted` says, a keyframe where `keyframes` asks: each layer's frame
    /// into its `outs`, with whether it's a keyframe, or `None` where the
    /// layer wasn't wanted or failed. Uploaded even when no layer is
    /// wanted, for the self-view.
    pub fn encode_shared(
        &mut self,
        picture: &Shared<'_>,
        wanted: &[bool],
        keyframes: &[bool],
        outs: &mut [Vec<u8>],
    ) -> Result<Vec<Option<bool>>> {
        if outs.len() < self.sizes().len() {
            bail!("a frame buffer for each layer");
        }
        match self {
            Self::Vulkan(layers) => layers.encode_shared(picture, wanted, keyframes, outs),
            Self::Vaapi(layers) => layers.encode_shared(picture, wanted, keyframes, outs),
        }
    }

    /// Hands `take` the picture uploaded last, scaled to `size` on the
    /// GPU, as RGBA rows: a camera's self-view.
    pub fn preview_uploaded(
        &mut self,
        size: (u32, u32),
        take: &mut dyn FnMut(&[u8]),
    ) -> Result<()> {
        match self {
            Self::Vulkan(layers) => layers.preview_uploaded(size, take),
            Self::Vaapi(layers) => layers.preview_uploaded(size, take),
        }
    }

    /// Sets `layer`'s bitrate in kbit/s from its next frame, without a
    /// keyframe.
    pub fn set_bitrate(&mut self, layer: usize, kbps: u32) {
        match self {
            Self::Vulkan(layers) => layers.set_bitrate(layer, kbps),
            Self::Vaapi(layers) => layers.set_bitrate(layer, kbps),
        }
    }
}

impl Engine {
    /// An encoder of `codec` for each of `layers`, at `fps`.
    pub fn open_layers(
        &self,
        codec: VideoCodec,
        layers: &[Layer],
        fps: u32,
    ) -> Result<LayeredEncoder> {
        if !self.codecs.contains(&codec) {
            bail!("{} doesn't encode {codec:?}", self.label());
        }
        Ok(match self.api {
            Api::Vulkan => {
                LayeredEncoder::Vulkan(Box::new(VulkanLayers::new(&self.node, codec, layers, fps)?))
            }
            Api::Vaapi => {
                LayeredEncoder::Vaapi(Box::new(VaapiLayers::new(&self.node, codec, layers, fps)?))
            }
        })
    }
}

/// Encoders of `codec` for `layers` from the first of `engines` that opens
/// them, as [`super::share::open`] goes: where Vulkan Video fails on a GPU
/// whose VA-API wasn't asked, VA-API there next. None when none opens.
pub fn open(
    engines: &[Engine],
    codec: VideoCodec,
    layers: &[Layer],
    fps: u32,
) -> Option<LayeredEncoder> {
    let attempt = |engine: &Engine| match engine.open_layers(codec, layers, fps) {
        Ok(encoder) => {
            let sizes: Vec<_> = layers.iter().map(|(size, _)| *size).collect();
            tracing::info!(
                engine = engine.label(),
                ?codec,
                ?sizes,
                "encoding the layers"
            );
            Some(encoder)
        }
        Err(error) => {
            tracing::warn!(
                engine = engine.label(),
                error = format!("{error:#}"),
                "no layered encoder opened"
            );
            None
        }
    };
    for engine in engines
        .iter()
        .filter(|engine| engine.codecs.contains(&codec))
    {
        if let Some(encoder) = attempt(engine) {
            return Some(encoder);
        }
        let asked = |other: &Engine| other.api == Api::Vaapi && other.node == engine.node;
        if engine.api != Api::Vulkan || engines.iter().any(asked) {
            continue;
        }
        match probe(Api::Vaapi, &engine.node) {
            Ok(fallback) if fallback.codecs.contains(&codec) => {
                if let Some(encoder) = attempt(&fallback) {
                    return Some(encoder);
                }
            }
            Ok(_) => {}
            Err(error) => tracing::info!(
                gpu = engine.node.label(),
                error = format!("{error:#}"),
                "VA-API doesn't encode the layers"
            ),
        }
    }
    None
}

#[cfg(test)]
#[path = "simulcast_tests.rs"]
mod tests;
