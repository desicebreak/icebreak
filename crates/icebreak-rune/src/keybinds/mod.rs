//! Keybinds: push to talk's key and the Keybinds page's, watched by the
//! root crate's watcher where the desktop lets it watch keys in every app,
//! and heard in this window too ([`heard`]), which runs them while no
//! other app hears the key. What a keybind is, and how it's kept, is the
//! core's (`icebreak_core::keybinds`); what's watched is `layout.toml`'s
//! ([`crate::voice_prefs`]).

use std::sync::Arc;

use icebreak_core::{
    application::Action as CoreAction,
    keybinds::{Action, Status, TALK_SHORTCUT, Watched},
    voice,
};

mod heard;
mod record;

pub use heard::hear_keys;
#[cfg(test)]
pub use record::recorded_key;
pub use record::{Recording, Target};

use crate::{pump::Inbound, window::Window};

/// The watcher, what it watches and what it said of where they work, and
/// how many watches there have been, so a word from an old one is let go.
#[derive(Default)]
pub struct Keybinds {
    watcher: Option<Box<dyn std::any::Any>>,
    pub watched: Vec<Watched>,
    pub status: Option<Status>,
    count: u64,
    /// A keybind's keys being recorded in Settings.
    pub recording: Option<Recording>,
}

impl Keybinds {
    /// What Voice says under push to talk's key, while it's watched.
    pub fn talk_note(&self) -> String {
        self.status
            .as_ref()
            .filter(|_| {
                self.watched
                    .iter()
                    .any(|watched| watched.id == TALK_SHORTCUT)
            })
            .map(Status::talk_note)
            .unwrap_or_default()
    }
}

/// What the watcher tells, from its own threads.
#[derive(Clone, Debug)]
pub enum Told {
    /// Where the keybinds work, and what the desktop gave each.
    Status(Status),
    /// A toggling keybind was pressed.
    Toggled(Action),
}

impl Window {
    /// Watches the keybinds as `layout.toml` has them now, if they changed:
    /// the old watcher goes first, ending its portal session.
    pub(crate) fn watch_keybinds(&mut self) {
        let wanted = self.prefs.voice.watched();
        if wanted == self.keybinds.watched {
            return;
        }
        let Some(send) = self.pump.sender() else {
            return;
        };
        self.keybinds.watcher = None;
        self.keybinds.status = None;
        self.keybinds.count += 1;
        self.keybinds.watched.clone_from(&wanted);
        let count = self.keybinds.count;
        let send = Arc::new(send);
        let toggles = send.clone();
        let toggled =
            Arc::new(move |action| toggles(Inbound::Keybind(count, Told::Toggled(action))));
        let told = Box::new(move |status| send(Inbound::Keybind(count, Told::Status(status))));
        self.keybinds.watcher =
            self.around
                .desktop()
                .watch_keybinds(wanted, self.client.runtime(), toggled, told);
    }

    /// The watcher told something, by the watch's count.
    pub(crate) fn keybind_told(&mut self, count: u64, told: Told) {
        if count != self.keybinds.count {
            return;
        }
        match told {
            Told::Status(status) => self.keybinds.status = Some(status),
            Told::Toggled(action) => self.keybind_toggled(action),
        }
    }

    #[cfg(test)]
    pub(crate) fn keybind_toggled_for_test(&mut self, action: Action) {
        self.keybind_toggled(action);
    }

    /// A toggling keybind went down.
    fn keybind_toggled(&mut self, action: Action) {
        tracing::debug!(?action, "keybind toggled");
        let voice = &self.client.state().voice;
        match action {
            Action::ToggleMute => {
                let muted = voice.muted;
                self.dispatch(CoreAction::Voice(voice::Command::Mute(!muted)));
            }
            Action::ToggleDeafen => {
                let deafened = voice.deafened;
                self.dispatch(CoreAction::Voice(voice::Command::Deafen(!deafened)));
            }
            Action::ToggleVoiceMode => {
                let talk = !self.prefs.voice.push_to_talk();
                self.prefs.set_push_to_talk(talk);
                self.watch_keybinds();
            }
            Action::ToggleStreamerMode => {
                let on = !self.prefs.streamer.on;
                self.prefs.set_streamer_on(on);
            }
            // Plugin keybinds aren't in the Rune window yet; holding keybinds
            // the watcher runs itself.
            Action::PluginBinding(_)
            | Action::Unassigned
            | Action::PushToTalk
            | Action::PushToMute
            | Action::Plugin => {}
        }
    }
}
