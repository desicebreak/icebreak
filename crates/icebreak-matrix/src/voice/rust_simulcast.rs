//! Video this account sends on the pure-Rust engine, as the transport's
//! [`EncodedVideoSource`]: a camera's simulcast layers, H264, and what
//! receivers ask of each. Each picture is encoded once for each layer
//! someone watches, as LiveKit says: on Linux on a GPU, every layer scaled
//! from one upload (`rust_gpu_simulcast`), elsewhere on the CPU
//! (`rust_cpu_simulcast`). Nothing is encoded until the transport
//! publishes the source.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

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
/// They're the sizes the encoders make, so the server picks the layer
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

    /// Where frames go, once the transport has published the source.
    pub(super) fn sender(&self) -> Option<mpsc::Sender<EncodedFrame>> {
        lock(&self.frames).clone()
    }

    /// Whether no one watches `layer`, as LiveKit says.
    pub(super) fn paused(&self, layer: usize) -> bool {
        self.paused[layer].load(Ordering::Relaxed)
    }

    /// How many layers there are.
    #[cfg(not(target_os = "linux"))]
    pub(super) fn count(&self) -> usize {
        self.layers.len()
    }

    /// What `layer` aims for now, in bits per second.
    #[cfg(not(target_os = "linux"))]
    pub(super) fn bitrate(&self, layer: usize) -> u32 {
        self.bitrates[layer].load(Ordering::Relaxed)
    }

    /// Whether `layer`'s next frame is to be a keyframe, which this takes.
    pub(super) fn take_keyframe(&self, layer: usize) -> bool {
        self.keyframes[layer].swap(false, Ordering::Relaxed)
    }

    /// Asks `layer` for a keyframe again, as after a frame that didn't go.
    pub(super) fn want_keyframe(&self, layer: usize) {
        self.keyframes[layer].store(true, Ordering::Relaxed);
    }

    /// Each layer's size and what it aims for now, in kbit/s, largest
    /// first.
    #[cfg(target_os = "linux")]
    pub(super) fn aimed(&self) -> impl Iterator<Item = ((u32, u32), u32)> + '_ {
        self.layers
            .iter()
            .zip(&self.bitrates)
            .map(|(layer, bitrate)| {
                let kbps = (bitrate.load(Ordering::Relaxed) / 1000).max(1);
                ((layer.width, layer.height), kbps)
            })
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

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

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
