//! A camera's simulcast layers encoded on a GPU, on Linux: each picture is
//! uploaded once as the camera films it, and each layer someone watches is
//! scaled from that upload and encoded there
//! (`icebreak_media::camera::gpu_layers`). The self-view is the same upload
//! read back. Nothing converts or encodes on the CPU.

use std::sync::Arc;
use std::time::Instant;

use icebreak_media::camera::{self, Shared, gpu::Encoders, gpu_layers::GpuLayers};
use icebreak_model::picture::{Feed, fit};

use super::rust_simulcast::{Layered, camera_layers};
use crate::rust_webrtc::video::{EncodedFrame, VideoCodec};

/// The most layers [`camera_layers`] makes.
const MOST: usize = 3;

/// Encodes a camera's pictures into a [`Layered`] source, on the camera's
/// thread.
pub(crate) struct GpuSimulcast {
    encoder: GpuLayers,
    /// The layers of the last picture, `(size, kbps)` largest first.
    layers: Vec<((u32, u32), u32)>,
    /// The capture clock's start, which every layer's frames are timed by.
    started: Instant,
}

impl GpuSimulcast {
    pub(crate) fn new(encoders: Encoders, started: Instant) -> Self {
        Self {
            encoder: encoders.start_layers(),
            layers: Vec::with_capacity(MOST),
            started,
        }
    }

    /// The size a picture is sent at: fit within the camera's largest, even.
    pub(crate) fn size(picture: &Shared<'_>) -> (u32, u32) {
        let bounds = (camera::WIDTH, camera::HEIGHT);
        let (width, height) = fit(picture.width, picture.height, bounds);
        ((width & !1).max(2), (height & !1).max(2))
    }

    /// Encodes `picture` for each layer of `source` someone watches, when
    /// it's published at the picture's size, and sends the frames. The
    /// picture is uploaded either way, for the self-view.
    pub(crate) fn encode(&mut self, source: Option<&Layered>, picture: &Shared<'_>) {
        let size = Self::size(picture);
        let source = source.filter(|source| source.size() == size);
        let frames = source.and_then(Layered::sender);
        self.layers.clear();
        match source {
            Some(source) => self.layers.extend(source.aimed()),
            None => self
                .layers
                .extend(camera_layers(size.0, size.1).iter().map(|layer| {
                    let kbps = layer.max_bitrate / 1000;
                    ((layer.width, layer.height), kbps)
                })),
        }
        let count = self.layers.len().min(MOST);
        let (mut wanted, mut keyframes) = ([false; MOST], [false; MOST]);
        if let (Some(source), Some(_)) = (source, &frames) {
            for layer in 0..count {
                wanted[layer] = !source.paused(layer);
                keyframes[layer] = wanted[layer] && source.take_keyframe(layer);
            }
        }
        let captured = self.started.elapsed();
        let encoded = self.encoder.encode(
            picture,
            &self.layers[..count],
            &wanted[..count],
            &keyframes[..count],
        );
        let (Some(source), Some(frames)) = (source, frames) else {
            return;
        };
        for (layer, encoded) in encoded.into_iter().enumerate() {
            let Some((data, keyframe)) = encoded else {
                // A keyframe asked for and not made is still owed.
                if keyframes[layer] {
                    source.want_keyframe(layer);
                }
                continue;
            };
            if keyframe {
                tracing::debug!(layer, bytes = data.len(), "a keyframe");
            }
            let sent = frames.try_send(EncodedFrame {
                codec: VideoCodec::H264,
                data: Arc::from(data),
                keyframe,
                layer: layer as u8,
                capture_time: captured,
            });
            // A frame that didn't go leaves the layer's receivers needing a
            // keyframe.
            if sent.is_err() {
                source.want_keyframe(layer);
            }
        }
    }

    /// Writes the picture uploaded last into `feed`, mirrored, at the size
    /// it shows a `width` by `height` picture.
    pub(crate) fn show(&mut self, feed: &Feed, width: u32, height: u32) {
        self.encoder.show(feed, width, height);
    }
}
