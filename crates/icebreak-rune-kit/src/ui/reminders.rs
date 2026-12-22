//! State the window keeps between frames for For Later's reminders.

use std::sync::Weak;

use icebreak_model::chat::SavedMessage;

/// What the one reminder timer was last set by.
#[derive(Default)]
pub struct Reminders {
    /// The saved messages it was worked out from: a change makes a new
    /// list, which this no longer points at.
    pub list: Weak<Vec<SavedMessage>>,
    /// The nearest reminder still to come, in Unix milliseconds.
    pub next: Option<u64>,
}
