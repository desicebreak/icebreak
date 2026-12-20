//! The invite codes messages link, looked up for their cards
//! (`view/message_cards`).

use icebreak_app_state::{Action, PlaceAction};

use crate::window::Window;

/// The invite codes of `body` the core hasn't looked up yet.
pub fn unresolved(w: &Window, body: &str) -> Vec<String> {
    if !w.prefs.link_previews {
        return Vec::new();
    }
    let known = &w.client.state().inline_invites;
    icebreak_app_state::discord::invite_codes(body)
        .into_iter()
        .filter(|code| !known.contains_key(code))
        .collect()
}

impl Window {
    /// Asks the core to look up the invites that messages `range` of the
    /// open conversation link, for their cards.
    pub fn resolve_invites(&mut self, range: std::ops::Range<usize>) {
        let messages = &self.client.state().messages;
        let end = range.end.min(messages.len());
        let codes: Vec<String> = messages[range.start.min(end)..end]
            .iter()
            .filter(|message| !message.deleted)
            .flat_map(|message| unresolved(self, &message.body))
            .collect();
        for code in codes {
            self.dispatch(Action::Place(PlaceAction::ResolveInlineInvite(code)));
        }
    }
}
