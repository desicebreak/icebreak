//! `dispatch` and `apply`, the two ways in: the window's actions and the backend's events.

use crate::application::prelude::*;
use icebreak_app_account::prelude::*;
#[cfg(feature = "plugins")]
use icebreak_app_plugins::prelude::*;
use icebreak_app_state::state::prelude::*;

#[doc(hidden)]
pub trait DriverActions {
    fn drive(&mut self, action: Action) -> Vec<Effect>;
    fn drive_event(&mut self, event: Event) -> Vec<Effect>;
    /// Shows a conversation on its way once it can, with what came of it
    /// meanwhile.
    fn open_ready(&mut self) -> Vec<Effect>;
}

impl DriverActions for Application {
    fn open_ready(&mut self) -> Vec<Effect> {
        let mut effects = self.settle_opening();
        while !self.opened.is_empty() {
            for event in std::mem::take(&mut self.opened) {
                effects.extend(self.apply_event(event));
            }
            effects.extend(self.settle_opening());
        }
        effects
    }

    fn drive(&mut self, action: Action) -> Vec<Effect> {
        // Scrolling the member list shows nothing new by itself.
        if matches!(action, Action::MemberRowsInView { .. }) {
            return self.dispatch_action(action);
        }
        // A keystroke in the composer shows no picture that wasn't on screen.
        let composing = matches!(
            action,
            Action::SetDraft(_) | Action::SetEditText(_) | Action::MentionQuery(_)
        );
        let mut effects = self.dispatch_action(action);
        effects.extend(self.open_ready());
        #[cfg(feature = "plugins")]
        self.plugins_sync_world();
        #[cfg(feature = "plugins")]
        effects.extend(self.plugins_place_moved());
        #[cfg(feature = "plugins")]
        self.plugins_hide_video(false);
        effects.extend(self.send_pending_message());
        effects.extend(self.show_panel_profile());
        if !composing {
            effects.extend(self.request_pictures());
        }
        effects
    }

    fn drive_event(&mut self, event: Event) -> Vec<Effect> {
        let mut effects = match self.hold_for_opening(event) {
            Some(event) => self.apply_event(event),
            None => vec![],
        };
        effects.extend(self.open_ready());
        // What a plugin's reads answer from follows the application's own
        // state, whether or not anything subscribed to an event.
        #[cfg(feature = "plugins")]
        self.plugins_sync_world();
        #[cfg(feature = "plugins")]
        effects.extend(self.plugins_place_moved());
        #[cfg(feature = "plugins")]
        self.plugins_hide_video(false);
        // A DM just started, or a thread asked for, opens once the lists
        // have it.
        if let Some(room) = self
            .pending_open
            .take_if(|room| self.state.rooms.iter().any(|listed| &listed.id == room))
        {
            if let Some((_, item)) = self.pending_jump.take_if(|(target, _)| *target == room) {
                effects.extend(self.jump_in_room(room.clone(), item));
            } else {
                effects.extend(self.dispatch(Action::Open(room.clone())));
            }
            if std::mem::take(&mut self.pending_call) {
                effects.extend(self.dispatch(Action::RequestJoinVoice(room)));
            }
        }
        if let Some(room) = self
            .pending_aside
            .take_if(|room| self.state.rooms.iter().any(|listed| &listed.id == room))
        {
            effects.extend(self.dispatch(Action::OpenAside(room)));
        }
        if let Some(server) = self
            .pending_onboarding
            .take_if(|server| self.state.servers.iter().any(|listed| &listed.id == server))
        {
            effects.extend(self.open_onboarding(server, true));
        } else if let Navigation::Server(server) = self.state.navigation.clone() {
            effects.extend(self.maybe_open_onboarding(&server));
        }
        if let Some(server) = self
            .pending_server
            .take_if(|server| self.state.servers.iter().any(|listed| &listed.id == server))
        {
            effects.extend(self.navigate(Navigation::Server(server)));
        }
        effects.extend(self.send_pending_message());
        effects.extend(self.show_panel_profile());
        effects.extend(self.request_pictures());
        effects
    }
}
