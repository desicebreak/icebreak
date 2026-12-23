//! What a phone does for Icebreak while its window doesn't run: behind
//! another app, on a locked screen, or swiped away. A computer's window keeps
//! running, so a computer has none of this.

/// The permanent notification behind which a phone keeps the connection, in
/// the person's language.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    /// The name its kind goes by in the system's notification settings.
    pub channel: String,
    pub title: String,
    pub text: String,
}

/// A phone's side of running in the background.
pub trait Background: Send + Sync {
    /// Whether this system can keep the connection with the window gone.
    fn can_keep(&self) -> bool {
        false
    }
    /// Whether the system lets Icebreak's notifications show.
    fn notifications_allowed(&self) -> bool {
        true
    }
    /// The window went out of sight, or came back: what's fetched ahead of
    /// being seen waits while it's out.
    fn hidden(&self, _hidden: bool) {}
    /// Keeps the connection behind `notice`; none stops keeping it. It's asked
    /// again each time the window comes back, as a system may refuse a start
    /// made from the background.
    fn keep(&self, _notice: Option<&Notice>) {}
    /// Puts the unread count on the app's icon, where the system doesn't
    /// count its notifications there by itself.
    fn badge(&self, _unread: u32) {}
    /// Runs what was handed to the window's thread while the window doesn't
    /// run. From any thread.
    fn pump(&self) {}
}
