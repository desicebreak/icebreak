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
        // The cards of the invites it links wait for what they're to.
        let codes: Vec<String> = self
            .state
            .opening
            .iter()
            .flat_map(|opening| opening.invites())
            .filter(|code| !self.state.inline_invites.contains_key(*code))
            .cloned()
            .collect();
        for code in codes {
            effects.extend(self.resolve_inline_invite(code));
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
            Action::SetDraft(_)
                | Action::SetAsideDraft(_)
                | Action::SetEditText(_)
                | Action::MentionQuery(_)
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
        let (check_pictures, check_onboarding) = match &event {
            Event::Room(RoomEvent::Typing { .. })
            | Event::Media(
                MediaEvent::Picture { .. }
                | MediaEvent::NoPicture(_)
                | MediaEvent::Image { .. }
                | MediaEvent::VoiceMessage(_),
            )
            | Event::Notify(_) => (false, false),
            Event::Voice(next) => (!same_voice_pictures(&self.state.voice, next), false),
            Event::Account(network, AccountEvent::View(view)) => {
                let before = self.state.account_on(*network).view.as_deref();
                let online_changed = before.is_none_or(|b| b.online() != view.online());
                let servers_changed =
                    before.is_none_or(|b| !Arc::ptr_eq(&b.servers, &view.servers));
                let rooms_changed = before.is_none_or(|b| !Arc::ptr_eq(&b.rooms, &view.rooms));
                let account_changed = before.is_none_or(|b| b.account != view.account);
                let favorites_changed = *network == Network::Discord
                    && before.is_none_or(|b| !Arc::ptr_eq(&b.favorites, &view.favorites));
                (
                    online_changed
                        || servers_changed
                        || rooms_changed
                        || account_changed
                        || favorites_changed,
                    *network == Network::Discord && (online_changed || servers_changed),
                )
            }
            _ => (true, true),
        };
        let mut needs_pictures = check_pictures || !self.opened.is_empty();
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
            needs_pictures = true;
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
            needs_pictures = true;
            effects.extend(self.dispatch(Action::OpenAside(room)));
        }
        if let Some(server) = self
            .pending_onboarding
            .take_if(|server| self.state.servers.iter().any(|listed| &listed.id == server))
        {
            effects.extend(self.open_onboarding(server, true));
        } else if check_onboarding && self.state.onboarding.is_none() && self.state.discord().online
        {
            let open = match &self.state.navigation {
                Navigation::Server(server)
                    if !self.dismissed_onboarding.contains(server)
                        && self.state.servers.iter().any(|known| {
                            &known.id == server
                                && (known.onboarding_needed || known.pending_verification)
                        }) =>
                {
                    Some(server.clone())
                }
                _ => None,
            };
            if let Some(server) = open {
                effects.extend(self.open_onboarding(server, false));
            }
        }
        if let Some(server) = self
            .pending_server
            .take_if(|server| self.state.servers.iter().any(|listed| &listed.id == server))
        {
            needs_pictures = true;
            effects.extend(self.navigate(Navigation::Server(server)));
        }
        effects.extend(self.send_pending_message());
        effects.extend(self.show_panel_profile());
        if needs_pictures {
            effects.extend(self.request_pictures());
        }
        effects
    }
}

fn same_voice_pictures(
    before: &icebreak_model::voice::State,
    after: &icebreak_model::voice::State,
) -> bool {
    before.participants.len() == after.participants.len()
        && before
            .participants
            .iter()
            .zip(&after.participants)
            .all(|(a, b)| a.avatar == b.avatar)
}
