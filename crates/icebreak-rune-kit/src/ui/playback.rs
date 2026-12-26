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
    /// Where its track is dragged to, in thousandths, until it's let go.
    pub seeking: Option<u32>,
    /// Whether the active video has been built since the last view started.
    pub drawn: Cell<bool>,
    /// Whether it was built for the view before that. The timeline builds its
    /// rows after the view returns, so this is what a view knows of them.
    pub drawn_before: Cell<bool>,
    /// Whether its picture is on screen, as Rune last reported it. A picture
    /// taken out of the view doesn't report leaving, which the two above
    /// cover.
    pub visible: Cell<bool>,
}

impl PlaybackUi {
    /// Starts a view, which has yet to build the video.
    pub fn new_view(&self) {
        self.drawn_before.set(self.drawn.replace(false));
    }

    /// Whether the active video's picture is in the window.
    pub fn on_screen(&self) -> bool {
        (self.drawn.get() || self.drawn_before.get()) && self.visible.get()
    }
}
