//! Discord's For Later, as this account's saved messages are held: the
//! inbox's tab lists them, a message's menu asks whether it is one, and the
//! window reminds of those due.

use std::sync::Arc;

use icebreak_model::chat::SavedMessage;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SavedState {
    /// The newest saved first. Each change makes a new list, so a view can
    /// tell it changed by its pointer.
    pub list: Arc<Vec<SavedMessage>>,
    /// Discord listed them once, so `list` is all of them.
    pub loaded: bool,
    pub loading: bool,
    /// Why the last listing didn't come.
    pub error: Option<String>,
}

impl SavedState {
    /// The saved message `item`, if it is one.
    pub fn find(&self, item: &str) -> Option<&SavedMessage> {
        self.list.iter().find(|saved| saved.item == item)
    }
}
