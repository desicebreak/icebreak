//! State the window keeps between frames for `view/message_menu`.

use crate::ui::message_quick::Quick;

/// An open message menu: its message, where it opened, and whether its
/// Apps are showing.
pub struct Menu {
    pub item: String,
    pub at: (f32, f32),
    pub apps: bool,
    /// Whether Create Reminder's times show.
    pub remind: bool,
    /// Only what `apps` or `remind` shows, as its toolbar button opens it.
    pub part: bool,
    /// What was selected in the timeline when it opened, for Copy selection.
    pub selected: Option<String>,
    /// The quick reactions at its head.
    pub quick: Vec<Quick>,
}

impl Menu {
    pub fn new(item: String, at: (f32, f32), selected: Option<String>) -> Self {
        Self {
            item,
            at,
            apps: false,
            remind: false,
            part: false,
            selected,
            quick: Vec::new(),
        }
    }
}
