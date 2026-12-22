//! Signing out of one network: its account and what was under way in its
//! rooms go, and the other networks' accounts run on. The sign-in screen
//! comes back only when no account is left.

use crate::application::network_taps::with_network;
use crate::application::prelude::*;
use icebreak_app_conversation::prelude::*;
use icebreak_app_state::prelude::*;

#[doc(hidden)]
pub trait SigningOut {
    /// The account on `network` signed out.
    fn logged_out(&mut self, network: Network) -> Vec<Effect>;
    /// Drops what was under way in `network`'s rooms: drafts, replies,
    /// files staged, a message sending or being edited, forwards and who
    /// was typing, whose ends would come from the session that's gone.
    fn forget_rooms_of(&mut self, network: Network);
}

impl SigningOut for Application {
    fn logged_out(&mut self, network: Network) -> Vec<Effect> {
        let others = self.state.accounts.iter().any(|account| {
            account.network != network && (account.signed_in.is_some() || account.linked)
        });
        if !others {
            // Signing out stops the helper too: what it was granted names
            // the account, and the state reset takes the plugin system with
            // it. A plugin runs again once Icebreak reopens plugins.
            #[cfg(feature = "plugins")]
            if let Some(mut plugins) = self.state.plugins.take() {
                plugins.shutdown();
            }
            let quiet = match self.state.speaking {
                Some(_) => vec![Effect::StopSpeaking],
                None => vec![],
            };
            self.reset();
            return quiet;
        }
        let window = self.state.primary().network == network;
        let mut effects = if self
            .state
            .selected
            .as_deref()
            .is_some_and(|room| Network::of(room) == network)
        {
            self.deselect()
        } else {
            vec![]
        };
        if matches!(&self.state.navigation, Navigation::Server(id) if Network::of(id) == network) {
            self.state.navigation = Navigation::DirectMessages;
        }
        if network == Network::Discord {
            effects.extend(self.forget_discord());
        } else {
            effects.extend(self.stop_speaking_of(network));
            self.forget_rooms_of(network);
            let account = self.state.account_on_mut(network);
            *account = AccountState::new(account.key, network);
            effects.extend(self.show_lists());
        }
        let account = self.state.account_on_mut(network);
        account.signed_in = None;
        account.trusted = false;
        account.storage = None;
        self.state.busy = false;
        self.state.notice = None;
        if window {
            self.state.online = false;
            self.take_window();
        }
        effects
    }

    fn forget_rooms_of(&mut self, network: Network) {
        let on = |room: &str| Network::of(room) == network;
        self.state.drafts.retain(|id, _| !on(id));
        self.state.compose.retain(|id, _| !on(id));
        self.state.staged.retain(|id, _| !on(id));
        if self.state.sending.as_deref().is_some_and(on) {
            self.state.sending = None;
            self.sent_draft = None;
            self.sent_reply = None;
            #[cfg(feature = "plugins")]
            {
                self.pending_send = None;
            }
            self.sent_files.clear();
        }
        if self.state.edit.as_ref().is_some_and(|edit| on(&edit.room)) {
            self.state.edit = None;
        }
        self.forwards.retain(|sent| !on(&sent.forwarding.room));
        self.state.typing_dms.retain(|room| !on(room));
        self.state.typing.retain(|room, _| !on(room));
    }
}

trait WindowTaking {
    /// The window's account signed out and another runs on: the Discord
    /// account linked beside it signs in for the window, and its card
    /// shows.
    fn take_window(&mut self);
}

impl WindowTaking for Application {
    fn take_window(&mut self) {
        if !self.state.discord().linked {
            return;
        }
        let storage = with_network(Network::Discord, |network| network.login_storage());
        self.signed_in(
            Network::Discord,
            "Discord".into(),
            true,
            storage.unwrap_or_default(),
        );
        if let Some(view) = self.state.discord().view.clone() {
            self.show_discord_card(&view);
        }
    }
}
