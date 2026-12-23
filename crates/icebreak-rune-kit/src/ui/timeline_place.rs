//! State the window keeps between frames for `timeline_place`.

/// Where the timeline is scrolled to, and where it was asked to go.
#[derive(Default)]
pub struct Place {
    /// The timeline is scrolled to its end.
    pub at_end: bool,
    /// The thread beside it is scrolled to its end.
    pub aside_at_end: bool,
    /// `AppState::unread_jump` as last followed.
    pub unread_jump: u64,
    /// `AppState::jump` as last followed.
    pub jump: Option<(String, u64)>,
    /// A jump was made whose place isn't known yet: nothing counts as read
    /// from where the timeline was before.
    pub settling: bool,
    /// Go to the end, as Jump to present asks.
    pub to_end: bool,
    /// The newest message as last seen, to notice one being sent.
    pub newest: Option<String>,
    /// The message jumped to, tinted until this time on the window's clock.
    pub tint: Option<(String, f64)>,
    /// The thread beside and its newest message as last reported in view;
    /// none while its end is out of view.
    pub aside_told: Option<(String, String)>,
}
