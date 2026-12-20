//! State the window keeps between frames for `permissions`.

use icebreak_core::application::Action;

/// The action that waited for the microphone's prompt, if one did.
#[derive(Default)]
pub struct Waiting {
    pub action: Option<Action>,
    /// The notifications' prompt was shown this run.
    pub notifications_asked: bool,
}
