//! State the window keeps between frames for `view/friends`.

use icebreak_app_state::AppState;
use rune::TextEdit;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FriendTab {
    #[default]
    Online,
    All,
    Pending,
    Blocked,
}

pub struct FriendsState {
    pub tab: FriendTab,
    pub filter: TextEdit,
    pub add_name: TextEdit,
    pub add_sent: bool,
    /// Whether Pending shows the friend requests that may be spam.
    pub spam_open: bool,
    /// Whether Message Requests is on its Spam tab.
    pub spam_requests: bool,
    pub menu_open: bool,
}

impl Default for FriendsState {
    fn default() -> Self {
        Self {
            tab: FriendTab::Online,
            filter: TextEdit::new(""),
            add_name: TextEdit::new(""),
            add_sent: false,
            spam_open: false,
            spam_requests: false,
            menu_open: false,
        }
    }
}

impl FriendsState {
    pub fn sync(&mut self, state: &AppState) {
        if state.dm_screen != Some(icebreak_app_state::DmScreen::Friends)
            || state.selected.is_some()
        {
            self.menu_open = false;
        }
        let sent = state
            .add_friend
            .as_ref()
            .is_some_and(|dialog| matches!(dialog.outcome, Some(Ok(_))));
        if sent && !self.add_sent {
            self.add_name = TextEdit::new("");
        }
        self.add_sent = sent;
    }
}
