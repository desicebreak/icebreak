//! Signing in, restoring and recovering a session, and signing out.

use crate::*;
use icebreak_protocol::backend::{SignInAnswers, Which};

#[doc(hidden)]
pub trait SessionActions {
    fn login(&mut self, homeserver: String, username: String, password: String) -> Vec<Effect>;
    fn recover(&mut self, key: String) -> Vec<Effect>;
    fn logout(&mut self) -> Vec<Effect>;
    /// Call when the backend could not accept an effect's command.
    fn backend_failed(&mut self, command: &Command);
    /// Call after the event stream closes. Error details from the last event survive.
    fn stopped(&mut self);
    fn reset(&mut self);
}

trait SessionHelpers {
    /// Ends what dialogs wait for once no answer can come: sending a friend
    /// request, saving the custom status and fetching a profile fail.
    fn stop_waiting(&mut self);
}

impl SessionActions for Application {
    fn login(&mut self, homeserver: String, username: String, password: String) -> Vec<Effect> {
        if self.state.busy || self.state.primary().signed_in.is_some() || self.state.preview {
            return vec![];
        }
        let homeserver = homeserver.trim().to_owned();
        let username = username.trim().to_owned();
        if homeserver.is_empty() || username.is_empty() || password.is_empty() {
            self.state.notice = Some("Enter your homeserver, Matrix ID, and password.".into());
            return vec![];
        }
        // The fields Matrix's sign-in reads; see `icebreak_matrix::chat::open`.
        self.start(Which::SignIn(SignInAnswers {
            network: Network::Matrix,
            answers: vec![
                ("homeserver", homeserver),
                ("username", username),
                ("password", password),
            ],
        }))
    }

    fn recover(&mut self, key: String) -> Vec<Effect> {
        if self.state.busy || self.state.preview || self.state.primary().signed_in.is_none() {
            return vec![];
        }
        // Recovery restarts sync, which a Matrix call's store goes with;
        // another network's call stays as it is.
        let matrix_call = (self.state.voice.room.as_deref())
            .is_some_and(|room| Network::of(room) == Network::Matrix);
        if self.state.voice.active() && matrix_call {
            self.state.notice = Some("Leave voice before recovering this device.".into());
            return vec![];
        }
        let key = key.trim().to_owned();
        if key.is_empty() {
            self.state.notice = Some("Enter your Matrix recovery key.".into());
            return vec![];
        }
        self.state.busy = true;
        self.state.notice = Some("Recovering encryption keys...".into());
        vec![Effect::Backend(Command::Account(AccountCommand::Recover(
            key,
        )))]
    }

    fn logout(&mut self) -> Vec<Effect> {
        if self.state.busy || self.state.sending.is_some() {
            return vec![];
        }
        if self.state.preview {
            self.reset();
            vec![]
        } else if self.state.primary().signed_in.is_some() {
            self.state.busy = true;
            self.state.notice = Some("Signing out...".into());
            let network = self.state.primary().network;
            vec![Effect::Backend(Command::Account(AccountCommand::Logout(
                network,
            )))]
        } else {
            vec![]
        }
    }

    fn backend_failed(&mut self, command: &Command) {
        match command {
            // A missing picture leaves an initial; it says nothing new.
            Command::Media(MediaCommand::Pictures(_) | MediaCommand::CancelPictures(_)) => {
                return;
            }
            // The backend's start sends the preference again.
            Command::Account(AccountCommand::ShowHiddenChannels(_)) => return,
            Command::Voice(_) => {
                self.state.voice.error = Some("Voice is unavailable. Reconnect and retry.".into());
                return;
            }
            Command::Room(RoomCommand::Send { room, .. })
            | Command::Room(RoomCommand::Edit { room, .. }) => {
                if self.state.sending.as_ref() == Some(room) {
                    self.state.sending = None;
                }
            }
            Command::Room(RoomCommand::Earlier(room)) => {
                if self.state.selected.as_ref() == Some(room) {
                    self.state.loading_history = false;
                    self.state.history_failed = true;
                }
            }
            Command::People(PeopleCommand::StartDm { .. }) => {
                if let Some(new_dm) = &mut self.state.new_dm {
                    new_dm.starting = false;
                }
                self.starting_dm = false;
            }
            Command::Account(AccountCommand::Recover(_))
            | Command::Account(AccountCommand::RefreshTrust)
            | Command::Account(AccountCommand::Logout(_)) => {
                self.state.busy = false;
            }
            _ => {}
        }
        self.stop_waiting();
        self.state.online = false;
        self.state.notice = Some(STOPPED.into());
    }

    fn stopped(&mut self) {
        let was_busy = self.state.busy;
        self.state.busy = false;
        self.state.online = false;
        self.state.sending = None;
        self.state.loading_history = false;
        self.stop_waiting();
        if self.state.primary().signed_in.is_some() && (self.state.notice.is_none() || was_busy) {
            self.state.notice = Some(STOPPED.into());
        }
    }

    fn reset(&mut self) {
        let selection_version = self.state.selection_version.wrapping_add(1);
        let reset_version = self.state.reset_version.wrapping_add(1);
        let people_changes = self.state.people_changes.wrapping_add(1);
        let reaction_uses = std::mem::take(&mut self.reaction_uses);
        let pinned = std::mem::take(&mut self.state.pinned);
        *self = Self::default();
        self.reaction_uses = reaction_uses;
        self.state.pinned = pinned;
        self.state.selection_version = selection_version;
        self.state.reset_version = reset_version;
        self.state.people_changes = people_changes;
    }
}

impl SessionHelpers for Application {
    fn stop_waiting(&mut self) {
        if let Some(dialog) = self
            .state
            .add_friend
            .as_mut()
            .filter(|dialog| dialog.sending)
        {
            dialog.sending = false;
            dialog.outcome = Some(Err(STOPPED.into()));
        }
        if let Some(editor) = self
            .state
            .status_editor
            .as_mut()
            .filter(|editor| editor.saving)
        {
            editor.saving = false;
            editor.error = Some(STOPPED.into());
        }
        let views = [&mut self.state.profile, &mut self.state.panel_profile];
        for view in views
            .into_iter()
            .flatten()
            .filter(|view| view.loading)
            .map(Arc::make_mut)
        {
            view.loading = false;
            view.note = Some("Discord didn't share the rest of this profile.".into());
        }
    }
}
