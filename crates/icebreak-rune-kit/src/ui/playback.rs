//! State the window keeps between frames for `view/playback`.

use std::cell::Cell;

use super::call_video::StreamPicture;

#[derive(Default)]
pub struct PlaybackUi {
    /// The last picture of the active video: `(item, index, picture, at_ms)`.
    /// One left on the GPU carries no time of its own.
    pub frame: Option<(String, usize, StreamPicture, Option<u64>)>,
    /// Whether the active video is expanded into the full-window overlay.
    pub fullscreen: bool,
    /// The active video's attachment, as of the last sync.
    pub clip: Option<(String, usize)>,
    /// Whether the last view drew the active video: the view clears it as it
    /// starts and sets it as it draws.
    pub drawn: Cell<bool>,
    /// Whether its picture is on screen, as Rune last reported it. A picture
    /// taken out of the view doesn't report leaving, which [`Self::drawn`]
    /// covers.
    pub visible: Cell<bool>,
}
