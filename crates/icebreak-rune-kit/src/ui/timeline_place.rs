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
    /// The first unread message the timeline last settled at.
    pub placed: Option<String>,
    /// `AppState::present_jump` as last followed.
    pub present_jump: u64,
    /// The message jumped to, tinted until this time on the window's clock.
    pub tint: Option<(String, f64)>,
    /// The thread beside and its newest message as last reported in view;
    /// none while its end is out of view.
    pub aside_told: Option<(String, String)>,
}

impl Place {
    /// The timeline is on its way to `first`, a conversation's first unread
    /// message, for the first time.
    pub fn placing(&self, first: &str) -> bool {
        self.settling && self.placed.as_deref() != Some(first)
    }
}
