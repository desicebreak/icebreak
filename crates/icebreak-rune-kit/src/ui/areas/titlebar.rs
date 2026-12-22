//! State the window keeps between frames for `area/titlebar`.

use std::cell::Cell;

pub struct Ui {
    /// Icebreak's own frame is the window's.
    pub own: bool,
    /// The bar shown this frame holds the Inbox.
    pub parts: Cell<bool>,
    /// Actual offset of workspace overlays below the window top.
    pub height: Cell<f32>,
}

impl Default for Ui {
    fn default() -> Self {
        Self {
            own: crate::titlebar::started_own(),
            parts: Cell::new(false),
            height: Cell::new(0.0),
        }
    }
}
