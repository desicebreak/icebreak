//! The title bar's state: whether the window opened without the desktop's
//! frame (`titlebar::started_own`), and whether the view this frame left the
//! Inbox and Help to the bar, which the conversation's header reads.

use std::cell::Cell;

pub struct Ui {
    /// Icebreak's own frame is the window's.
    pub own: bool,
    /// The bar shown this frame holds the Inbox and Help.
    pub parts: Cell<bool>,
}

impl Default for Ui {
    fn default() -> Self {
        Self {
            own: crate::titlebar::started_own(),
            parts: Cell::new(false),
        }
    }
}
