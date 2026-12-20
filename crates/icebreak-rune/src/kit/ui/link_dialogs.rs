//! State the window keeps between frames for `view/link_dialogs`.

/// What's chosen in the open dialog.
#[derive(Default)]
pub struct LinkUi {
    /// The authorization's list of servers is open.
    pub guild_menu: bool,
    /// The address last copied from it.
    pub copied: Option<String>,
}
