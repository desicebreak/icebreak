//! Discord's For Later: messages this account bookmarked, or asked to be
//! reminded of.

use std::sync::Arc;

use super::ChatMessage;

/// A message saved for later. A reminder is one with a `due_ms`.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedMessage {
    /// Its conversation's room id.
    pub room: String,
    /// The message's item, as the timeline names it.
    pub item: String,
    /// When it was saved, and when its reminder is due, in Unix
    /// milliseconds.
    pub saved_ms: u64,
    pub due_ms: Option<u64>,
    /// The message; none once it was deleted.
    pub message: Option<Arc<ChatMessage>>,
}
