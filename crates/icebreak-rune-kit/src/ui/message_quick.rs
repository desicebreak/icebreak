//! State the window keeps between frames for `view/message_quick`.

/// A quick reaction: its key, and for a custom emoji the address of its
/// picture, loaded as the menu opens.
#[derive(Clone)]
pub struct Quick {
    pub key: String,
    pub picture: Option<String>,
}
