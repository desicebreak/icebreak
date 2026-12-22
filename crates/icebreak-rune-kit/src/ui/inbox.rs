//! State the window keeps between frames for `view/inbox`.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InboxTab {
    #[default]
    Unreads,
    Mentions,
    ForLater,
}

/// Window-local state for the Inbox panel.
pub struct InboxUi {
    pub open: bool,
    pub tab: InboxTab,
    pub mentions_everyone: bool,
    pub mentions_roles: bool,
    pub mentions_server_only: bool,
}

impl Default for InboxUi {
    fn default() -> Self {
        Self {
            open: false,
            tab: InboxTab::Unreads,
            mentions_everyone: true,
            mentions_roles: true,
            mentions_server_only: false,
        }
    }
}
