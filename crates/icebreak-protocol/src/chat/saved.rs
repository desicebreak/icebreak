//! Discord's For Later: what the window asks of the saved messages, its
//! bookmarks and reminders, and what comes back.

use super::SavedMessage;

#[derive(Clone)]
pub enum SavedCommand {
    /// List them; [`SavedEvent::Listed`] follows.
    List,
    /// Bookmark the message `item` of `room`, or with `due_ms` remind of it
    /// then, in Unix milliseconds. Saving a saved one again sets its
    /// reminder, or with none takes it off. [`SavedEvent::Changed`] follows,
    /// and a failure comes back as [`RoomEvent::RoomError`].
    ///
    /// [`RoomEvent::RoomError`]: super::RoomEvent::RoomError
    Save {
        room: String,
        item: String,
        due_ms: Option<u64>,
    },
    /// Forget a saved message; [`SavedEvent::Removed`] follows.
    Unsave { room: String, item: String },
}

pub enum SavedEvent {
    /// A new gateway session, which may have missed changes: they are to be
    /// listed again.
    Stale,
    /// [`SavedCommand::List`]'s messages, the newest saved first, or why
    /// they didn't come.
    Listed(Result<Vec<SavedMessage>, String>),
    /// One was saved or its reminder changed, here or on another device.
    Changed(Box<SavedMessage>),
    /// One was forgotten.
    Removed { item: String },
}
