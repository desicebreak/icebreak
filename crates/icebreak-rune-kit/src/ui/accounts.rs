//! State the window keeps between frames for `view/accounts`.

use icebreak_core::application::AppState;

/// What the window keeps of the dialog: whether Add Account's step shows
/// and how many accounts were linked as it began, to tell another came.
#[derive(Default)]
pub struct Accounts {
    pub adding: bool,
    pub linked: usize,
    /// The dialog was open at the last sync.
    pub shown: bool,
}

impl Accounts {
    /// Add Account's step shows.
    #[cfg(test)]
    pub fn adding(&self) -> bool {
        self.adding
    }

    /// Whether the linking steps show in place of the accounts.
    pub fn linking(&self, state: &AppState) -> bool {
        self.adding || state.discord_link.is_some()
    }
}
