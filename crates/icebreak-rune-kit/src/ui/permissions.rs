//! State the window keeps between frames for `permissions`.

use icebreak_app_state::Action;

/// What goes ahead once the microphone's prompt is answered.
pub enum Waits {
    Action(Action),
    /// The window's own work, as the mic test is.
    Then(fn(&mut crate::window::Window)),
}

/// What waited for the microphone's prompt, if something did.
#[derive(Default)]
pub struct Waiting {
    pub waits: Option<Waits>,
    /// The notifications' prompt was shown this run.
    pub notifications_asked: bool,
}
