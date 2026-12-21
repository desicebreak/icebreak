//! Video this account sends on the pure-Rust engine, as the transport's
//! [`EncodedVideoSource`]: each picture is encoded once for each simulcast
//! layer, with the encoder Discord's camera and Go Live use
//! (`icebreak_media::encode`), H264 on x264 or the GPU's. Each smaller layer
//! is the one before halved, every 2×2 block of it averaged. A layer no one
//! watches, as LiveKit says, isn't encoded, and nothing is until the
//! transport publishes the source.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use icebreak_discord_voice_net::rtp::Codec;
use icebreak_media::encode::{CLOCK, Effort, Encoder};
use icebreak_model::picture::I420;
use tokio::sync::mpsc;

use crate::rust_webrtc::video::{EncodedFrame, EncodedVideoSource, VideoCodec, VideoLayer};

/// LiveKit's bitrate for a camera layer as tall as this or taller, as its
/// clients' presets have it for 16:9.
const BITRATES: [(u32, u32); 6] = [
    (1080, 3_000_000),
    (720, 1_700_000),
    (540, 800_000),
    (360, 450_000),
    (180, 160_000),
    (0, 90_000),
];
/// The shortest layer simulcast makes, as LiveKit's clients' smallest.
const SHORTEST: u32 = 180;

/// A camera's layers for pictures of `width` by `height`, as LiveKit's
/// clients send 720p: the picture, then each half of the last while it's at
/// least 180 rows, at most three, each with LiveKit's bitrate for its size.
/// They're the sizes [`Simulcast`] encodes, so the server picks the layer
/// a view asks for by its true size.
pub(crate) fn camera_layers(width: u32, height: u32) -> Vec<VideoLayer> {
    let mut size = (width & !1, height & !1);
    let mut layers = Vec::new();
    while layers.len() < 3 && (layers.is_empty() || size.1 >= SHORTEST) {
        let max_bitrate = BITRATES
            .iter()
            .find(|&&(rows, _)| size.1 >= rows)
            .map_or(BITRATES[5].1, |&(_, bitrate)| bitrate);
        layers.push(VideoLayer {
            width: size.0,
            height: size.1,
            max_bitrate,
        });
        size = ((size.0 / 2) & !1, (size.1 / 2) & !1);
    }
    layers
}

/// What the transport and the encoding share: where frames go, and what
/// receivers asked for.
pub(crate) struct Layered {
    layers: Vec<VideoLayer>,
    frames: Mutex<Option<mpsc::Sender<EncodedFrame>>>,
    keyframes: Vec<AtomicBool>,
    paused: Vec<AtomicBool>,
    /// What each layer aims for, in bits per second: its ceiling until the
    /// transport shares out what the link carries.
    bitrates: Vec<AtomicU32>,
}

impl Layered {
    /// A source of `layers`, largest first.
    pub(crate) fn new(layers: Vec<VideoLayer>) -> Arc<Self> {
        let flags = |value| layers.iter().map(|_| AtomicBool::new(value)).collect();
        Arc::new(Self {
            keyframes: flags(true),
            paused: flags(false),
            bitrates: layers
                .iter()
                .map(|layer| AtomicU32::new(layer.max_bitrate))
                .collect(),
            frames: Mutex::new(None),
            layers,
        })
    }

    /// The largest layer's size, the pictures'.
    pub(crate) fn size(&self) -> (u32, u32) {
        (self.layers[0].width, self.layers[0].height)
    }

    fn sender(&self) -> Option<mpsc::Sender<EncodedFrame>> {
        lock(&self.frames).clone()
    }

    fn paused(&self, layer: usize) -> bool {
        self.paused[layer].load(Ordering::Relaxed)
    }

    /// What each layer aims for now, `None` while paused.
    #[cfg(test)]
    pub(crate) fn aims(&self) -> Vec<Option<u32>> {
        (0..self.layers.len())
            .map(|layer| {
                (!self.paused(layer)).then(|| self.bitrates[layer].load(Ordering::Relaxed))
            })
            .collect()
    }
}

impl EncodedVideoSource for Layered {
    fn codec(&self) -> VideoCodec {
        VideoCodec::H264
    }

    fn layers(&self) -> Vec<VideoLayer> {
        self.layers.clone()
    }

    fn start(&self, frames: mpsc::Sender<EncodedFrame>) {
        *lock(&self.frames) = Some(frames);
        for keyframe in &self.keyframes {
            keyframe.store(true, Ordering::Relaxed);
        }
    }

    fn request_keyframe(&self, layer: u8) {
        if let Some(keyframe) = self.keyframes.get(usize::from(layer)) {
            keyframe.store(true, Ordering::Relaxed);
        }
    }

    fn set_layer_bitrate(&self, layer: u8, bits_per_second: Option<u32>) {
        let layer = usize::from(layer);
        let Some(paused) = self.paused.get(layer) else {
            return;
        };
        if let Some(bitrate) = bits_per_second {
            self.bitrates[layer].store(bitrate, Ordering::Relaxed);
        }
        let was = paused.swap(bits_per_second.is_none(), Ordering::Relaxed);
        if was && bits_per_second.is_some() {
            self.keyframes[layer].store(true, Ordering::Relaxed);
        }
    }

    fn stop(&self) {
        *lock(&self.frames) = None;
    }
}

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
        let count = source.layers.len();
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
        let count = self.source.layers.len();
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
                source.keyframes[layer].store(true, Ordering::Relaxed);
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
    let kbps = (source.bitrates[layer].load(Ordering::Relaxed) / 1000).max(1);
    if fresh {
        *encoder = Encoder::new(Codec::H264, size.0, size.1, fps, kbps, Effort::Light, None)
            .inspect_err(|error| tracing::warn!(%error, layer, "could not encode the video"))
            .ok();
    }
    let encoder = encoder.as_mut()?;
    if encoder.bitrate() != kbps
        && let Err(error) = encoder.set_bitrate(kbps)
    {
        tracing::debug!(%error, layer, "kept the bitrate");
    }
    let keyframe = source.keyframes[layer].swap(false, Ordering::Relaxed) || fresh;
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

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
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

    #[test]
    fn a_layer_wanted_again_starts_with_a_keyframe() {
        let source = Layered::new(camera_layers(1280, 720));
        let sizes: Vec<_> = source
            .layers()
            .iter()
            .map(|layer| (layer.width, layer.height))
            .collect();
        assert_eq!(sizes, [(1280, 720), (640, 360), (320, 180)]);
        assert_eq!(camera_layers(640, 360).len(), 2);
        assert_eq!(camera_layers(1920, 1080)[0].max_bitrate, 3_000_000);
        assert_eq!(camera_layers(320, 180).len(), 1);
        for keyframe in &source.keyframes {
            keyframe.store(false, Ordering::Relaxed);
        }
        source.set_layer_bitrate(1, None);
        assert!(source.paused(1));
        source.set_layer_bitrate(1, Some(300_000));
        assert!(!source.paused(1));
        assert!(source.keyframes[1].load(Ordering::Relaxed));
        assert_eq!(source.bitrates[1].load(Ordering::Relaxed), 300_000);
        assert!(!source.keyframes[0].load(Ordering::Relaxed));
    }
}
