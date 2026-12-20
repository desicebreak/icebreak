//! State the window keeps between frames for `view/friends`.

use icebreak_core::application::AppState;
use rune::TextEdit;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FriendTab {
    #[default]
    Online,
    All,
    Blocked,
}

pub struct FriendsState {
    pub tab: FriendTab,
    pub filter: TextEdit,
    pub add_name: TextEdit,
    pub add_sent: bool,
    pub spam_open: bool,
}

impl Default for FriendsState {
    fn default() -> Self {
        Self {
            tab: FriendTab::Online,
            filter: TextEdit::new(""),
            add_name: TextEdit::new(""),
            add_sent: false,
            spam_open: false,
        }
    }
}

impl FriendsState {
    pub fn sync(&mut self, state: &AppState) {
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
