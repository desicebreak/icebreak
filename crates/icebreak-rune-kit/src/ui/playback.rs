//! State the window keeps between frames for `view/playback`.

use rune::Pixels;

#[derive(Default)]
pub struct PlaybackUi {
    /// Last decoded frame for the active video: `(item, index, pixels, at_ms)`.
    pub frame: Option<(String, usize, Pixels, u64)>,
    /// Whether the active video is expanded into the full-window overlay.
    pub fullscreen: bool,
}
