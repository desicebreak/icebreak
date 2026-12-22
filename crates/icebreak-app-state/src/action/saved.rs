//! For Later's actions.

/// What the person, or the window's reminder timer, does with the saved
/// messages.
#[derive(Clone, Debug)]
pub enum SavedAction {
    /// List them, unless they're listed or on their way.
    Load,
    /// Bookmark the message `item` of the open timelines, or with `due_ms`
    /// remind of it then, in Unix milliseconds.
    Save { item: String, due_ms: Option<u64> },
    /// Take off a saved message's reminder, keeping its bookmark.
    Unremind(String),
    /// Forget a saved message.
    Unsave(String),
    /// A saved message's reminder is due: tell of it.
    Remind(String),
}
