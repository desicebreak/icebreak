//! Simulcast through VA-API: an encoder for each layer on one display, so
//! a picture in shared memory is copied to the GPU once and video
//! processing scales it from that copy into each layer's surface.

use std::borrow::Borrow;

use anyhow::{Result, bail};

use super::encoder::VaapiEncoder;
use crate::{HwEncoder, VideoCodec, frame::Shared, linux::nodes::RenderNode};

/// The layers' encoders, largest first. The first's video processing
/// uploads each picture, scales it for every layer, and reads the
/// self-view back.
pub struct VaapiLayers {
    encoders: Vec<VaapiEncoder>,
}

impl VaapiLayers {
    /// An encoder of `codec` on `node` for each of `layers`, `(size, kbps)`
    /// largest first, at `fps`.
    pub fn new(
        node: &RenderNode,
        codec: VideoCodec,
        layers: &[((u32, u32), u32)],
        fps: u32,
    ) -> Result<Self> {
        if layers.is_empty() {
            bail!("no layers to encode");
        }
        let display = super::open(node)?;
        let encoders = layers
            .iter()
            .map(|&(size, kbps)| VaapiEncoder::on(&display, node, codec, size, fps, kbps))
            .collect::<Result<_>>()?;
        Ok(Self { encoders })
    }

    pub fn engine(&self) -> &str {
        self.encoders[0].engine()
    }

    /// Each layer's size.
    pub fn sizes(&self) -> Vec<(u32, u32)> {
        self.encoders.iter().map(VaapiEncoder::size).collect()
    }

    /// As [`super::super::vulkan::VulkanLayers::encode_shared`]: one upload,
    /// each wanted layer encoded from it.
    pub fn encode_shared(
        &mut self,
        picture: &Shared<'_>,
        wanted: &[bool],
        keyframes: &[bool],
        outs: &mut [Vec<u8>],
    ) -> Result<Vec<Option<bool>>> {
        let (first, rest) = self.encoders.split_first_mut().expect("one layer at least");
        first.convert.put(picture)?;
        let mut encoded = Vec::with_capacity(rest.len() + 1);
        let mut failed = None;
        for layer in 0..=rest.len() {
            if !wanted.get(layer).copied().unwrap_or(false) {
                encoded.push(None);
                continue;
            }
            let keyframe = keyframes.get(layer).copied().unwrap_or(false);
            let out = &mut outs[layer];
            let result = if layer == 0 {
                first.input().and_then(|input| {
                    first
                        .convert
                        .convert_uploaded(Borrow::borrow(&input), first.size())?;
                    first.encode_input(input, keyframe, out)
                })
            } else {
                let encoder = &mut rest[layer - 1];
                encoder.input().and_then(|input| {
                    first
                        .convert
                        .convert_uploaded(Borrow::borrow(&input), encoder.size())?;
                    encoder.encode_input(input, keyframe, out)
                })
            };
            match result {
                Ok(key) => encoded.push(Some(key)),
                Err(error) => {
                    encoded.push(None);
                    failed.get_or_insert(error);
                }
            }
        }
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
