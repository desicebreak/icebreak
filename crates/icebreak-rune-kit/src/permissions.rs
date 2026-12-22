//! The permissions a phone asks for as they're needed (docs/client/rune.md,
//! "Compact layout"). The microphone's is asked before it's first opened: a
//! call, a voice message or the mic test waits for the answer, then goes ahead, allowed or
//! not, since the core already says "Check permissions" when the microphone
//! won't open. The notifications' (Android 13 and later) is asked once an
//! account is linked.

use icebreak_app_state::{Action, SettingsAction};
use icebreak_model::voice::Command;

use crate::{ui::permissions::Waits, window::Window};

impl Window {
    /// Whether `action` opens the microphone: joins a call, unmutes in one,
    /// or records a voice message. Clicking a voice channel joins it, and so
    /// does calling someone.
    fn opens_microphone(&self, action: &Action) -> bool {
        match action {
            Action::RequestJoinVoice(_)
            | Action::StartVideoCall(_)
            | Action::AcceptCall(_)
            | Action::StartVoiceRecording
            | Action::Settings(SettingsAction::CallPerson(_))
            | Action::Voice(Command::Join(_) | Command::Mute(false)) => true,
            Action::SelectRoom(id) => self
                .client
                .state()
                .rooms
                .iter()
                .any(|room| &room.id == id && room.voice),
            _ => false,
        }
    }

    /// `action`, or none if it waits for the microphone's permission, which
    /// is asked for now.
    pub fn gate_microphone(&mut self, action: Action) -> Option<Action> {
        if !self.opens_microphone(&action) || self.around.desktop().microphone_allowed() {
            return Some(action);
        }
        self.wait_for_microphone(Waits::Action(action));
        None
    }

    /// Runs `then`, which opens the microphone, now or once the permission's
    /// prompt is answered.
    pub fn with_microphone(&mut self, then: fn(&mut Window)) {
        if self.around.desktop().microphone_allowed() {
            then(self);
        } else {
            self.wait_for_microphone(Waits::Then(then));
        }
    }

    /// Keeps the latest thing that waits, asking unless a prompt is showing.
    fn wait_for_microphone(&mut self, waits: Waits) {
        if self.around.permissions.waits.replace(waits).is_none() {
            self.around.desktop().ask_microphone();
        }
    }

    /// The prompt was answered: what waited goes ahead.
    pub fn microphone_answered(&mut self) {
        match self.around.permissions.waits.take() {
            Some(Waits::Action(action)) => self.dispatch_now(action),
            Some(Waits::Then(then)) => then(self),
            None => {}
        }
    }

    /// Asks for notifications once an account is linked, where the system
    /// wants asking.
    pub fn ask_notifications(&mut self) {
        let state = self.client.state();
        if self.around.permissions.notifications_asked || state.primary().signed_in.is_none() {
            return;
        }
        self.around.permissions.notifications_asked = true;
        #[cfg(not(desktop))]
        rune_notify::request_permission(|permission| {
            tracing::info!(?permission, "the notification permission");
        });
    }
}
