//! State the window keeps between frames for `view/call_video`.

use icebreak_model::picture::Feed;
use rune::{El, NativeSurface, Pixels, SurfaceFit};
use std::collections::HashMap;

#[derive(Default)]
pub struct CallVideoUi {
    /// Preview camera feed requested by Settings → Voice & Video.
    pub preview_feed: Option<Feed>,
    pub preview_frame: Option<Pixels>,
    /// Live camera frames keyed by participant ID.
    pub participant_frames: HashMap<String, Pixels>,
    /// Live preview of this account's shared screen.
    pub share_frame: Option<StreamPicture>,
    /// Live frames of watched remote streams keyed by participant ID.
    pub watching_frames: HashMap<String, StreamPicture>,
    /// The GPU the window draws on, once told to the stream workers.
    pub display_noted: bool,
}

/// A watched stream's newest picture, or the shared screen's: RGBA the CPU
/// decoded or read back, or the GPU's own, pushed to a surface Rune samples
/// on the GPU.
pub enum StreamPicture {
    Pixels(Pixels),
    Gpu(GpuStream),
}

impl StreamPicture {
    /// `el` showing the picture, fitted as `fit` says.
    pub fn fill(&self, el: El, fit: SurfaceFit) -> El {
        match self {
            Self::Pixels(pixels) => el.pixels_fit(pixels, fit),
            Self::Gpu(gpu) => el.native_surface(&gpu.surface, fit),
        }
    }
}

/// A stream whose pictures stay on the GPU: the surface they're shown on,
/// and each buffer of the decoder's imported once.
#[derive(Default)]
pub struct GpuStream {
    pub surface: NativeSurface,
    /// The pictures pushed, which number each.
    pub pushed: u64,
    /// The last picture couldn't be shown, which the log has said.
    pub failing: bool,
    /// Rune's view of each buffer, by the worker's id, while the worker
    /// keeps it.
    #[cfg(target_os = "linux")]
    pub buffers: HashMap<u64, GpuBuffer>,
}

/// A decoder's buffer as the window imports it.
#[cfg(target_os = "linux")]
pub struct GpuBuffer {
    /// Gone once the worker forgets the buffer and no picture in it is
    /// left.
    pub source: std::sync::Weak<icebreak_media_hw::linux::DmabufBuffer>,
    pub imported: std::sync::Arc<rune::native_surface::linux::DmabufBuffer>,
}
