//! A camera's pictures encoded on a GPU into simulcast layers, as a Matrix
//! call sends them: each picture is uploaded once, and each layer someone
//! watches is scaled from that upload and encoded there (see
//! `icebreak_media_hw::linux::simulcast`). The self-view is the same upload
//! read back. Nothing converts or encodes on the CPU.

use anyhow::Result;
use icebreak_media_hw::{
    frame::Shared,
    linux::simulcast::{self, Layer, LayeredEncoder},
};
use icebreak_model::picture::Feed;

use super::gpu::{Encoders, mirror_into};

impl Encoders {
    /// The layered encoder, on the thread that encodes.
    pub fn start_layers(self) -> GpuLayers {
        GpuLayers {
            found: self,
            encoder: None,
            applied: Vec::new(),
            unsent: Vec::new(),
            keyframes: Vec::new(),
            outs: Vec::new(),
            failing: false,
        }
    }
}

/// A camera's layered encoder, opened again when the layers change.
pub struct GpuLayers {
    found: Encoders,
    /// The encoder and the layers it was opened for.
    encoder: Option<(LayeredEncoder, Vec<(u32, u32)>)>,
    /// Each layer's bitrate as last set, in kbit/s.
    applied: Vec<u32>,
    /// Which layers have encoded nothing since the encoder opened, whose
    /// next frame is a keyframe.
    unsent: Vec<bool>,
    /// Reused per-frame keyframe flags for the encoder.
    keyframes: Vec<bool>,
    /// Each layer's last frame.
    outs: Vec<Vec<u8>>,
    /// Whether the last picture failed, so a failing camera says so once.
    failing: bool,
}

impl GpuLayers {
    /// Encodes `picture` into each of `layers`, `(size, kbps)` largest
    /// first, that `wanted` says, a keyframe where `keyframes` asks or the
    /// layer's first at these sizes: each layer's frame and whether it's a
    /// keyframe, `None` where it wasn't wanted or failed. A failure is
    /// logged once until a picture encodes. The picture is uploaded even
    /// when no layer is wanted, for the self-view.
    pub fn encode(
        &mut self,
        picture: &Shared<'_>,
        layers: &[Layer],
        wanted: &[bool],
        keyframes: &[bool],
    ) -> Vec<Option<(&[u8], bool)>> {
        match self.try_encode(picture, layers, wanted, keyframes) {
            Ok(encoded) => {
                self.failing = false;
                encoded
                    .into_iter()
                    .zip(&self.outs)
                    .map(|(key, out)| key.map(|key| (&out[..], key)))
                    .collect()
            }
            Err(error) => {
                if !std::mem::replace(&mut self.failing, true) {
                    tracing::warn!(error = format!("{error:#}"), "could not encode the camera");
                }
                vec![None; layers.len()]
            }
        }
    }

    fn try_encode(
        &mut self,
        picture: &Shared<'_>,
        layers: &[Layer],
        wanted: &[bool],
        keyframes: &[bool],
    ) -> Result<Vec<Option<bool>>> {
        let fresh = self.encoder.as_ref().is_none_or(|(_, opened)| {
            opened.len() != layers.len()
                || opened
                    .iter()
                    .zip(layers)
                    .any(|(opened, &(size, _))| *opened != size)
        });
        if fresh {
            self.encoder = None;
            let found = &self.found;
            let Some(encoder) = simulcast::open(&found.engines, found.codec, layers, found.fps)
            else {
                anyhow::bail!("no GPU opened an encoder for the camera's layers");
            };
            let sizes = layers.iter().map(|(size, _)| *size).collect();
            self.encoder = Some((encoder, sizes));
            self.applied = layers.iter().map(|(_, kbps)| *kbps).collect();
            self.unsent = vec![true; layers.len()];
            self.outs = vec![Vec::new(); layers.len()];
            self.found.vulkan = None;
        }
        let (encoder, _) = self.encoder.as_mut().expect("opened above");
        for (layer, ((_, kbps), applied)) in layers.iter().zip(&mut self.applied).enumerate() {
            if kbps != applied {
                encoder.set_bitrate(layer, *kbps);
                *applied = *kbps;
            }
        }
        self.keyframes.clear();
        self.keyframes.extend(
            (0..layers.len())
                .map(|layer| self.unsent[layer] || keyframes.get(layer).copied().unwrap_or(false)),
        );
        let encoded = encoder.encode_shared(picture, wanted, &self.keyframes, &mut self.outs)?;
        for (unsent, encoded) in self.unsent.iter_mut().zip(&encoded) {
            *unsent &= encoded.is_none();
        }
        Ok(encoded)
    }

    /// Writes the picture uploaded last into `feed`, mirrored, at the size
    /// it shows a `width` by `height` picture. Off screen, it reads nothing
    /// back.
    pub fn show(&mut self, feed: &Feed, width: u32, height: u32) {
        if let Some((encoder, _)) = &mut self.encoder {
            mirror_into(feed, width, height, |size, take| {
                encoder.preview_uploaded(size, take)
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc, time::Duration};

    use icebreak_media_hw::{
        frame::DRM_FORMAT_YUYV,
        linux::test_screen::{HEIGHT, TestCamera, WIDTH, pipewire_runs},
    };

    use super::*;
    use crate::camera::{Camera, MakeRawSink, gpu::VideoCodec};

    /// A PipeWire camera encodes on a GPU into its layers: each layer's
    /// first frame a keyframe, one no one watches not encoded until someone
    /// does, and the self-view read back from the same upload.
    #[test]
    fn a_call_camera_encodes_its_layers_on_a_gpu() {
        if !pipewire_runs() {
            eprintln!("no PipeWire: nothing filmed");
            return;
        }
        crate::pipewire::ready();
        let Ok(encoders) = Encoders::find(VideoCodec::H264, 30, 450) else {
            eprintln!("no GPU encodes H264: nothing encoded");
            return;
        };
        let filming = TestCamera::start(DRM_FORMAT_YUYV, (WIDTH, HEIGHT)).unwrap();
        let feed = Feed::new();
        feed.show_at(Some((WIDTH / 2, HEIGHT / 2)));
        let (frames, encoded) = mpsc::channel();
        let shown = feed.clone();
        let layers: Vec<Layer> = vec![((WIDTH, HEIGHT), 450), ((WIDTH / 2, HEIGHT / 2), 160)];
        let make: MakeRawSink = Box::new(move || {
            let mut encoder = encoders.start_layers();
            let mut count = 0;
            Box::new(move |picture| {
                // The small layer from the third picture on.
                let wanted = [true, count >= 2];
                let encoded: Vec<_> = encoder
                    .encode(picture, &layers, &wanted, &[false; 2])
                    .into_iter()
                    .map(|frame| frame.map(|(data, keyframe)| (data.len(), keyframe)))
                    .collect();
                count += 1;
                let _ = frames.send(encoded);
                encoder.show(&shown, picture.width, picture.height);
            })
        });
        let camera = Camera::open_raw(Some(&filming.id), (WIDTH, HEIGHT, 30), make).unwrap();
        let next = || encoded.recv_timeout(Duration::from_secs(10)).unwrap();
        let (first, second, third) = (next(), next(), next());
        drop(camera);
        assert!(matches!(first[0], Some((1.., true))), "{first:?}");
        assert_eq!(first[1], None);
        assert!(matches!(second[0], Some((1.., false))), "{second:?}");
        assert_eq!(second[1], None);
        assert!(matches!(third[1], Some((1.., true))), "{third:?}");
        let size = feed.take(|frame| frame.size());
        assert_eq!(size, Some((WIDTH / 2, HEIGHT / 2)), "self-view");
    }
}
