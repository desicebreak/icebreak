//! State the window keeps between frames for `view/call_video`.

use icebreak_model::{picture::Feed, voice::Watching};
use rune::{El, NativeSurface, Pixels, SurfaceFit};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
};

#[derive(Default)]
pub struct CallVideoUi {
    /// Preview camera feed requested by Settings → Voice & Video.
    pub preview_feed: Option<Feed>,
    pub preview_frame: Option<Pixels>,
    /// Live camera frames keyed by participant ID: RGBA, or the GPU's
    /// own pictures.
    pub participant_frames: HashMap<String, StreamPicture>,
    /// Live preview frame of this account's shared screen.
    pub share_frame: Option<StreamPicture>,
    /// Whether the last view drew this account's stream, in its tile or in
    /// the corner: the view clears it as it starts and sets it as it draws
    /// the picture. Together with [`Self::own_visible`], it says whether
    /// the stream worker writes the preview at all.
    pub own_drawn: std::cell::Cell<bool>,
    /// Whether this account's stream's picture is on screen, as Rune last
    /// reported it (`on_visible`). A picture taken out of the view doesn't
    /// report leaving, which [`Self::own_drawn`] covers.
    pub own_visible: bool,
    /// Others' cameras the last view drew, in a tile or in the corner, by
    /// participant id, as [`Self::own_drawn`] says of this account's stream.
    pub cameras_drawn: std::cell::RefCell<HashSet<String>>,
    /// Those of them Rune last reported on screen (`on_visible`): the only
    /// cameras asked for and decoded, besides the popped-out ones.
    pub cameras_visible: HashSet<String>,
    /// Live frames of watched remote streams keyed by participant ID.
    pub watching_frames: HashMap<String, StreamPicture>,
    /// The watched streams the last view drew: it clears them as it starts.
    pub watched_drawn: RefCell<HashSet<String>>,
    /// The app is out of sight: a phone's decoders rest.
    pub away: bool,
    /// The GPU the window draws on, once told to the stream workers.
    pub display_noted: bool,
}

impl CallVideoUi {
    /// The picture to show of a watched stream: none while no decoder here
    /// takes it, however many it showed before.
    pub fn watched_picture(&self, watching: &Watching) -> Option<&StreamPicture> {
        // Asked for only to draw it.
        self.watched_drawn
            .borrow_mut()
            .insert(watching.user.clone());
        self.watching_frames
            .get(&watching.user)
            .filter(|_| !watching.undecodable)
    }
}

/// A watched stream's newest picture, or the shared screen's: RGBA the CPU
/// decoded or read back, or the GPU's own, pushed to a surface Rune samples
/// on the GPU.
pub enum StreamPicture {
    Pixels(Pixels),
    Gpu(GpuStream),
}

impl StreamPicture {
    /// The picture's size, once one arrived.
    pub fn size(&self) -> Option<(u32, u32)> {
        let size = match self {
            Self::Pixels(pixels) => pixels.size(),
            Self::Gpu(gpu) => gpu.size,
        };
        (size.0 > 0 && size.1 > 0).then_some(size)
    }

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
    /// The last picture's size upright, where its buffer says it.
    pub size: (u32, u32),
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
