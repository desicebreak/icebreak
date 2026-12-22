//! A camera's simulcast layers encoded on the CPU, where no GPU path
//! does it (off Linux): each picture is encoded once for each layer, with
//! the encoder Discord's camera and Go Live use (`icebreak_media::encode`).
//! Each smaller layer is the one before halved, every 2×2 block of it
//! averaged. A layer no one watches isn't encoded, and nothing is until the
//! transport publishes the source.

use std::sync::Arc;
use std::time::Instant;

use icebreak_discord_voice_net::rtp::Codec;
use icebreak_media::encode::{CLOCK, Effort, Encoder};
use icebreak_model::picture::I420;

use super::rust_simulcast::Layered;
use crate::rust_webrtc::video::{EncodedFrame, VideoCodec};

/// Encodes pictures into a [`Layered`] source, on the thread they come on.
pub(crate) struct Simulcast {
    source: Arc<Layered>,
    encoders: Vec<Option<Encoder>>,
    /// Each smaller layer's planes, reused picture after picture.
    halves: Vec<Vec<u8>>,
    fps: u32,
    /// The capture clock's start, which every layer's frames are timed by.
    started: Instant,
}

impl Simulcast {
    pub(crate) fn new(source: Arc<Layered>, fps: u32, started: Instant) -> Self {
        let count = source.count();
        Self {
            encoders: (0..count).map(|_| None).collect(),
            halves: vec![Vec::new(); count.saturating_sub(1)],
            source,
            fps,
            started,
        }
    }

    /// The source the layers go to.
    pub(crate) fn source(&self) -> &Arc<Layered> {
        &self.source
    }

    /// Encodes `picture` for every layer someone watches, and sends the
    /// frames. Nothing is encoded before the source is published.
    pub(crate) fn encode(&mut self, picture: &I420<'_>) {
        let Some(frames) = self.source.sender() else {
            return;
        };
        let count = self.source.count();
        let Some(smallest) = (0..count).rev().find(|&layer| !self.source.paused(layer)) else {
            return;
        };
        let captured = self.started.elapsed();
        let pts = captured.as_micros() as u64 * CLOCK / 1_000_000;
        let Self {
            source,
            encoders,
            halves,
            fps,
            ..
        } = self;
        let mut current = *picture;
        let mut halves = halves.as_mut_slice();
        for (layer, encoder) in encoders.iter_mut().enumerate().take(smallest + 1) {
            if layer > 0 {
                let Some((planes, rest)) = std::mem::take(&mut halves).split_first_mut() else {
                    return;
                };
                current = halve(&current, planes);
                halves = rest;
            }
            if source.paused(layer) {
                continue;
            }
            let Some(frame) = encode(source, (encoder, *fps), layer, &current, pts) else {
                continue;
            };
            let sent = frames.try_send(EncodedFrame {
                codec: VideoCodec::H264,
                data: Arc::from(&*frame.data),
                keyframe: frame.keyframe,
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
}

/// Encodes one layer's picture, with a new encoder at a new size, at the
/// bitrate the layer aims for now.
fn encode(
    source: &Layered,
    (encoder, fps): (&mut Option<Encoder>, u32),
    layer: usize,
    picture: &I420<'_>,
    pts: u64,
) -> Option<icebreak_media::encode::Frame> {
    // The encoder takes even sizes.
    let size = (picture.width & !1, picture.height & !1);
    let fresh = encoder
        .as_ref()
        .is_none_or(|encoder| encoder.size() != size);
    let kbps = (source.bitrate(layer) / 1000).max(1);
    if fresh {
        *encoder = Encoder::new(Codec::H264, size.0, size.1, fps, kbps, Effort::Light, false)
            .inspect_err(|error| tracing::warn!(%error, layer, "could not encode the video"))
            .ok();
    }
    let encoder = encoder.as_mut()?;
    if encoder.bitrate() != kbps
        && let Err(error) = encoder.set_bitrate(kbps)
    {
        tracing::debug!(%error, layer, "kept the bitrate");
    }
    let keyframe = source.take_keyframe(layer) || fresh;
    match encoder.encode_picture(picture, pts, keyframe) {
        Ok(frame) => frame,
        Err(error) => {
            tracing::warn!(%error, layer, "could not encode the video");
            None
        }
    }
}

/// `picture` at half its size, rounded down to even, into `planes`.
fn halve<'a>(picture: &I420<'_>, planes: &'a mut Vec<u8>) -> I420<'a> {
    let (width, height) = ((picture.width / 2) & !1, (picture.height / 2) & !1);
    let (chroma_width, chroma_height) = (width / 2, height / 2);
    let luma = (width * height) as usize;
    let chroma = (chroma_width * chroma_height) as usize;
    planes.resize(luma + 2 * chroma, 0);
    let (y, rest) = planes.split_at_mut(luma);
    let (u, v) = rest.split_at_mut(chroma);
    shrink((picture.y, picture.strides[0]), y, (width, height));
    shrink(
        (picture.u, picture.strides[1]),
        u,
        (chroma_width, chroma_height),
    );
    shrink(
        (picture.v, picture.strides[2]),
        v,
        (chroma_width, chroma_height),
    );
    I420 {
        width,
        height,
        y,
        u,
        v,
        strides: [width, chroma_width, chroma_width],
    }
}

/// One plane at half its size: each output sample the mean of a 2×2 block.
fn shrink((plane, stride): (&[u8], u32), out: &mut [u8], (width, height): (u32, u32)) {
    let (stride, width) = (stride as usize, width as usize);
    for (row, out) in out
        .chunks_exact_mut(width)
        .take(height as usize)
        .enumerate()
    {
        let top = &plane[2 * row * stride..];
        let bottom = &plane[(2 * row + 1) * stride..];
        for (column, sample) in out.iter_mut().enumerate() {
            let at = 2 * column;
            let sum = u16::from(top[at])
                + u16::from(top[at + 1])
                + u16::from(bottom[at])
                + u16::from(bottom[at + 1]);
            *sample = ((sum + 2) / 4) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halving_averages_each_block_to_an_even_size() {
        // 6×4 luma with a stride of 8, chroma 3×2 with a stride of 4.
        let y: Vec<u8> = (0..32).map(|at| (at % 8 * 10) as u8).collect();
        let (u, v) = (vec![100; 8], vec![200; 8]);
        let picture = I420 {
            width: 6,
            height: 4,
            y: &y,
            u: &u,
            v: &v,
            strides: [8, 4, 4],
        };
        let mut planes = Vec::new();
        let half = halve(&picture, &mut planes);
        // 3×2 rounds down to 2×2, whose chroma is 1×1.
        assert_eq!((half.width, half.height), (2, 2));
        assert_eq!(half.y, [5, 25, 5, 25]);
        assert_eq!((half.u, half.v), (&[100][..], &[200][..]));
    }
}
