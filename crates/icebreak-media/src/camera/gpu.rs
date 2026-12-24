//! A camera's pictures encoded on a GPU, as a Discord call sends them: each
//! is uploaded once, scaled and converted to NV12 and encoded there (see
//! `share::open`), and the self-view is the same picture scaled to its
//! tile on the GPU and read back. Nothing converts or encodes on the CPU.

use anyhow::{Result, bail};
pub use icebreak_media_hw::VideoCodec;
use icebreak_media_hw::{
    frame::Shared,
    linux::{
        share::{self, Engine, ShareEncoder},
        vulkan,
    },
};
use icebreak_model::{
    picture::{Feed, fit},
    voice::NO_CAMERA_ENCODING,
};

/// The GPUs that encode a camera, found before it opens, so a camera with
/// none fails to start; the encoder itself opens on the camera's thread,
/// as VA-API's stays on the thread that made it.
pub struct Encoders {
    /// What may encode, in the order to try.
    pub(super) engines: Vec<Engine>,
    pub(super) codec: VideoCodec,
    pub(super) fps: u32,
    kbps: u32,
    /// The Vulkan instance the probes made, kept until the first encoder
    /// opens, which takes it up rather than load the drivers again.
    pub(super) vulkan: Option<vulkan::Keep>,
}

impl Encoders {
    /// Finds the GPUs that encode `codec`, or fails with what the voice
    /// panel says when none does.
    pub fn find(codec: VideoCodec, fps: u32, kbps: u32) -> Result<Self> {
        let vulkan = vulkan::keep();
        let engines: Vec<Engine> = share::engines(None, &[])
            .into_iter()
            .filter(|engine| engine.codecs.contains(&codec))
            .collect();
        if engines.is_empty() {
            tracing::warn!(?codec, "no GPU encodes the camera");
            bail!(NO_CAMERA_ENCODING);
        }
        let order: Vec<String> = engines.iter().map(Engine::label).collect();
        tracing::info!(?order, "encoders for the camera");
        Ok(Self {
            engines,
            codec,
            fps,
            kbps,
            vulkan,
        })
    }

    /// The encoder, on the thread that encodes.
    pub fn start(self) -> GpuEncoder {
        GpuEncoder {
            found: self,
            encoder: None,
            last_len: 16 * 1024,
            failing: false,
        }
    }
}

/// A camera's encoder, opened again when the picture's size changes.
pub struct GpuEncoder {
    found: Encoders,
    /// The encoder and the size it codes.
    encoder: Option<(ShareEncoder, (u32, u32))>,
    /// Capacity hint from recent frames so `encode` avoids repeated growth reallocs.
    last_len: usize,
    /// Whether the last picture failed, so a failing camera says so once.
    failing: bool,
}

impl GpuEncoder {
    /// Encodes `picture` scaled to fit `bounds`, a keyframe if `keyframe`
    /// or the first at its size: the frame, and whether it's a keyframe.
    /// None when it failed, which is logged once until a picture encodes.
    pub fn encode(
        &mut self,
        picture: &Shared<'_>,
        bounds: (u32, u32),
        keyframe: bool,
    ) -> Option<(Vec<u8>, bool)> {
        let mut out = Vec::with_capacity(self.last_len);
        let keyframe = self.encode_into(picture, bounds, keyframe, &mut out)?;
        Some((out, keyframe))
    }

    /// Encodes `picture` into `out`, reusing `out`'s allocation, and returns
    /// whether the frame is a keyframe.
    pub fn encode_into(
        &mut self,
        picture: &Shared<'_>,
        bounds: (u32, u32),
        keyframe: bool,
        out: &mut Vec<u8>,
    ) -> Option<bool> {
        let encoded = self.try_encode_into(picture, bounds, keyframe, out);
        match encoded {
            Ok(keyframe) => {
                self.failing = false;
                if !out.is_empty() {
                    self.last_len = out.len().max(16 * 1024);
                }
                Some(keyframe)
            }
            Err(error) => {
                if !std::mem::replace(&mut self.failing, true) {
                    tracing::warn!(error = format!("{error:#}"), "could not encode the camera");
                }
                None
            }
        }
    }

    fn try_encode_into(
        &mut self,
        picture: &Shared<'_>,
        bounds: (u32, u32),
        keyframe: bool,
        out: &mut Vec<u8>,
    ) -> Result<bool> {
        // Encoders take even sizes.
        let (width, height) = fit(picture.width, picture.height, bounds);
        let size = ((width & !1).max(2), (height & !1).max(2));
        let fresh = self
            .encoder
            .as_ref()
            .is_none_or(|(_, coded)| *coded != size);
        if fresh {
            self.encoder = None;
            let found = &self.found;
            let opened = share::open(
                &found.engines,
                None,
                found.codec,
                size,
                found.fps,
                found.kbps,
            );
            let Some(encoder) = opened else {
                bail!("no GPU opened an encoder for the camera");
            };
            self.encoder = Some((encoder, size));
            self.found.vulkan = None;
        }
        let (encoder, _) = self.encoder.as_mut().expect("opened above");
        out.clear();
        encoder.encode_shared(picture, keyframe || fresh, out)
    }

    /// Writes the picture encoded last into `feed`, mirrored, as people see
    /// themselves, at the size it shows a `width` by `height` picture.
    /// Off screen, it reads nothing back.
    pub fn show(&mut self, feed: &Feed, width: u32, height: u32) {
        if let Some((encoder, _)) = &mut self.encoder {
            mirror_into(feed, width, height, |size, take| {
                encoder.preview_uploaded(size, take)
            });
        }
    }
}

/// Writes what `preview` reads back into `feed`, mirrored, at the size it
/// shows a `width` by `height` picture; off screen, it reads nothing.
pub(super) fn mirror_into(
    feed: &Feed,
    width: u32,
    height: u32,
    preview: impl FnOnce((u32, u32), &mut dyn FnMut(&[u8])) -> Result<()>,
) {
    let Some(size) = feed.size_for(width, height) else {
        return;
    };
    let row = size.0 as usize * 4;
    let mut take = |rgba: &[u8]| {
        feed.write(size.0, size.1, |pixels| {
            for (from, to) in rgba.chunks_exact(row).zip(pixels.chunks_exact_mut(row)) {
                let pixels = from.as_chunks::<4>().0.iter().rev();
                for (pixel, into) in pixels.zip(to.as_chunks_mut::<4>().0) {
                    *into = *pixel;
                }
            }
        });
    };
    if let Err(error) = preview(size, &mut take) {
        tracing::debug!(error = format!("{error:#}"), "no self-view read back");
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc, time::Duration};

    use icebreak_media_hw::{
        frame::{DRM_FORMAT_NV12, DRM_FORMAT_YUV420, DRM_FORMAT_YUYV},
        linux::test_screen::{HEIGHT, TestCamera, WIDTH, pipewire_runs},
    };
    use icebreak_model::picture::Feed;

    use super::*;
    use crate::camera::{Camera, MakeRawSink};

    /// A PipeWire camera filming YUY2, NV12 or I420 encodes on a GPU into
    /// H264 a call can send, starting with a keyframe, and its self-view
    /// comes back at the size its tile shows.
    #[test]
    fn a_call_camera_encodes_on_a_gpu() {
        if !pipewire_runs() {
            eprintln!("no PipeWire: nothing filmed");
            return;
        }
        crate::pipewire::ready();
        let Ok(found) = Encoders::find(VideoCodec::H264, 30, 1500) else {
            eprintln!("no GPU encodes H264: nothing encoded");
            return;
        };
        let order: Vec<String> = found.engines.iter().map(Engine::label).collect();
        eprintln!("encoders: {order:?}");
        drop(found);
        for fourcc in [DRM_FORMAT_YUYV, DRM_FORMAT_NV12, DRM_FORMAT_YUV420] {
            let filming = TestCamera::start(fourcc, (WIDTH, HEIGHT)).unwrap();
            let encoders = Encoders::find(VideoCodec::H264, 30, 1500).unwrap();
            let feed = Feed::new();
            feed.show_at(Some((WIDTH / 2, HEIGHT / 2)));
            let (frames, encoded) = mpsc::channel();
            let shown = feed.clone();
            let make: MakeRawSink = Box::new(move || {
                let mut encoder = encoders.start();
                Box::new(move |picture| {
                    if let Some(frame) = encoder.encode(picture, (WIDTH, HEIGHT), false) {
                        let _ = frames.send(frame);
                    }
                    encoder.show(&shown, picture.width, picture.height);
                })
            });
            let size = (WIDTH, HEIGHT, 30);
            let camera = Camera::open_raw(Some(&filming.id), size, make).unwrap();
            let (first, keyframe) = encoded.recv_timeout(Duration::from_secs(10)).unwrap();
            let (second, _) = encoded.recv_timeout(Duration::from_secs(5)).unwrap();
            drop(camera);
            assert!(keyframe, "{fourcc:#x}: the first frame is a keyframe");
            assert!(first.starts_with(&[0, 0, 0, 1]), "{fourcc:#x}: Annex B");
            // A keyframe carries its sequence parameters: NAL type 7.
            let sps = first
                .windows(4)
                .any(|at| at[..3] == [0, 0, 1] && at[3] & 0x1f == 7);
            assert!(sps, "{fourcc:#x}: no SPS in the keyframe");
            assert!(!second.is_empty(), "{fourcc:#x}");
            let size = feed.take(|frame| frame.size());
            assert_eq!(
                size,
                Some((WIDTH / 2, HEIGHT / 2)),
                "{fourcc:#x}: self-view"
            );
        }
    }
}
