//! The window's built-in shortcuts, from the keymap the Keybinds page lists
//! (`assets/keybinds/default.json`), as the iced window heard them: Ctrl or
//! Ctrl+Shift or Ctrl+Alt with a letter, a punctuation mark, Enter or an
//! arrow, wherever the keys are, a field's too. Voice controls work while a
//! dialog is open, like the account buttons; the rest wait for it.

use std::sync::LazyLock;

use icebreak_core::application::{Action, Navigation, network_link};
use rune::{Key, KeyEvent, Mods};
use serde::Deserialize;

use crate::{
    view::{account, header, picker::PickerTab, settings::Section},
    window::Window,
};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Shortcut {
    Help,
    Mute,
    Deafen,
    Pins,
    Inbox,
    MarkTopInbox,
    Members,
    Emoji,
    Stickers,
    Upload,
    CopyLink,
    JoinServer,
    CurrentCall,
    Answer,
    StartCall,
    PreviousServer,
    NextServer,
}

#[derive(Deserialize)]
struct Keymap {
    bindings: Vec<Binding>,
}

#[derive(Deserialize)]
struct Binding {
    modifiers: Chord,
    key: Bound,
    action: Shortcut,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Chord {
    Ctrl,
    CtrlShift,
    CtrlAlt,
    CtrlAltShift,
}

impl Chord {
    fn held(self, mods: Mods) -> bool {
        let (shift, alt) = match self {
            Self::Ctrl => (false, false),
            Self::CtrlShift => (true, false),
            Self::CtrlAlt => (false, true),
            Self::CtrlAltShift => (true, true),
        };
        mods.primary() && !mods.logo && mods.shift == shift && mods.alt == alt
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Bound {
    Character(char),
    Named(Named),
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Named {
    Enter,
    ArrowUp,
    ArrowDown,
}

static KEYMAP: LazyLock<Keymap> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../assets/keybinds/default.json"))
        .expect("assets/keybinds/default.json holds the built-in keymap")
});

impl Bound {
    fn matches(&self, key: &Key) -> bool {
        match (self, key) {
            (Self::Character(want), Key::Command(got)) => got.eq_ignore_ascii_case(want),
            (Self::Character(want), Key::Text(got)) => {
                got.chars().eq(std::iter::once(*want))
                    || (want.is_ascii_alphabetic() && got.eq_ignore_ascii_case(&want.to_string()))
            }
            (Self::Named(Named::Enter), Key::Enter) => true,
            (Self::Named(Named::ArrowUp), Key::Up) => true,
            (Self::Named(Named::ArrowDown), Key::Down) => true,
            _ => false,
        }
    }
}

/// The shortcut `event` is, if it is one.
pub fn pressed(event: &KeyEvent) -> Option<Shortcut> {
    if !event.mods.primary() {
        return None;
    }
    KEYMAP
        .bindings
        .iter()
        .find(|binding| binding.modifiers.held(event.mods) && binding.key.matches(&event.key))
        .map(|binding| binding.action)
}

impl Window {
    /// Runs the shortcut `event` is, when it is one; true when it did.
    pub fn shortcut_key(&mut self, event: &KeyEvent) -> bool {
        let state = self.client.state();
        if !(state.preview || state.account.is_some()) || self.keybinds.recording.is_some() {
            return false;
        }
        // Shift+Page Up jumps to the channel's oldest unread message.
        if event.key == Key::PageUp && event.mods.shift && !event.mods.primary() && !event.mods.alt
        {
            if state.first_unread.is_some() && !self.shielded() {
                self.dispatch(Action::JumpToUnread);
            }
            return true;
        }
        let Some(shortcut) = pressed(event) else {
            return false;
        };
        self.shortcut(shortcut);
        true
    }

    fn shortcut(&mut self, shortcut: Shortcut) {
        use Shortcut::*;
        // Voice controls work while a dialog is open, like the account
        // buttons.
        match shortcut {
            Mute => return self.shortcut_voice(false),
            Deafen => return self.shortcut_voice(true),
            Help => return self.open_settings_on(Section::Keybinds),
            _ => {}
        }
        if self.shielded() {
            return;
        }
        let state = self.client.state();
        let room = state.selected_room();
        match shortcut {
            Pins if room.is_some_and(|room| room.capabilities.pins && !room.forum) => {
                header::toggle_pins(self);
            }
            Inbox => self.toggle_inbox(),
            MarkTopInbox => self.mark_top_unread(),
            Members if room.is_some_and(|room| room.voice_chat()) => {
                let open = state.voice_chat;
                self.dispatch(Action::ShowVoiceChat(!open));
            }
            Members if state.lists_members() => {
                let showing = self
                    .roster
                    .open
                    .unwrap_or(self.mobile.layout().width >= 1000.0);
                header::toggle_members(self, showing);
            }
            Emoji if state.selected.is_some() => self.open_picker(PickerTab::Emoji),
            Stickers if state.can_pick_stickers() => self.open_picker(PickerTab::Stickers),
            Upload => self.attach_files(crate::view::uploads::Place::Channel),
            CopyLink => {
                if let Some(place) = state.selected.clone() {
                    self.areas.menus.copy = Some(network_link(&place));
                }
            }
            JoinServer => self.dispatch(Action::OpenJoinServer),
            CurrentCall if state.voice.active() => self.dispatch(Action::GoToCall),
            Answer => {
                let ringing = crate::view::call::dm::ringing(state)
                    .next()
                    .map(|room| room.id.clone());
                if let Some(room) = ringing {
                    self.dispatch(Action::AcceptCall(room));
                }
            }
            StartCall => {
                if let Some(room) = room.filter(|room| room.direct && room.capabilities.dm_calls)
                    && state.can_join_voice(&room.id)
                {
                    let id = room.id.clone();
                    self.dispatch(Action::RequestJoinVoice(id));
                }
            }
            PreviousServer | NextServer => self.step_server(shortcut == NextServer),
            _ => {}
        }
    }

    /// Whether a dialog, menu or the switcher is over the workspace, which
    /// the shortcuts that act on it leave alone.
    fn shielded(&self) -> bool {
        let state = self.client.state();
        self.settings.open
            || self.picker.open
            || state.switcher.is_some()
            || state.viewer.is_some()
            || self.areas.menus.menu.is_some()
            || self.escape_dialog_action().is_some()
            || self.escape_modal_action().is_some()
    }

    /// Mute or deafen: in a call, the call's; out of one, what the next
    /// joins do.
    fn shortcut_voice(&mut self, deafen: bool) {
        use icebreak_core::voice::{Command, Phase};
        let voice = &self.client.state().voice;
        if !voice.active() {
            account::toggle_on_join(self, deafen);
            return;
        }
        if !matches!(voice.phase, Phase::Connected | Phase::Reconnecting) {
            return;
        }
        let command = if deafen {
            Command::Deafen(!voice.deafened)
        } else if voice.speaking_blocked() {
            return;
        } else {
            Command::Mute(!voice.muted)
        };
        self.dispatch(Action::Voice(command));
    }

    /// The server before or after the open one, the DM home at either end,
    /// as Discord's Ctrl+Alt+Up and Down step.
    fn step_server(&mut self, forward: bool) {
        let state = self.client.state();
        let count = state.servers.len();
        let current = match &state.navigation {
            Navigation::Server(id) => state.servers.iter().position(|server| server.id == *id),
            _ => None,
        };
        let next = match (current, forward) {
            (Some(index), true) if index + 1 < count => Some(index + 1),
            (Some(index), false) => index.checked_sub(1),
            (None, true) if count > 0 => Some(0),
            (None, false) if count > 0 => Some(count - 1),
            _ => None,
        };
        self.dispatch(Action::Navigate(match next {
            Some(index) => Navigation::Server(state.servers[index].id.clone()),
            None => Navigation::DirectMessages,
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: Key, mods: Mods) -> Option<Shortcut> {
        pressed(&KeyEvent { key, mods })
    }

    fn ctrl() -> Mods {
        Mods {
            cmd: true,
            ctrl: true,
            ..Mods::default()
        }
    }

    #[test]
    fn the_keymap_files_chords_are_found() {
        assert_eq!(press(Key::Command('p'), ctrl()), Some(Shortcut::Pins));
        assert_eq!(press(Key::Text("p".into()), ctrl()), Some(Shortcut::Pins));
        assert_eq!(press(Key::Enter, ctrl()), Some(Shortcut::Answer));
        assert_eq!(press(Key::Command('/'), ctrl()), Some(Shortcut::Help));
        let shifted = Mods {
            shift: true,
            ..ctrl()
        };
        assert_eq!(press(Key::Command('m'), shifted), Some(Shortcut::Mute));
        assert_eq!(
            press(Key::Command('e'), shifted),
            Some(Shortcut::MarkTopInbox)
        );
        assert_eq!(press(Key::Command('e'), ctrl()), Some(Shortcut::Emoji));
        let alt = Mods {
            alt: true,
            ..ctrl()
        };
        assert_eq!(press(Key::Up, alt), Some(Shortcut::PreviousServer));
        assert_eq!(press(Key::Down, alt), Some(Shortcut::NextServer));
    }

    #[test]
    fn a_plain_letter_or_the_wrong_modifiers_are_no_shortcut() {
        assert_eq!(press(Key::Text("p".into()), Mods::default()), None);
        let alt = Mods {
            alt: true,
            ..ctrl()
        };
        assert_eq!(press(Key::Command('p'), alt), None);
    }
}
