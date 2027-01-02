//! The window hearing keys for keybinds: every key going down or up, by
//! Rune's window-wide hooks, which hear it before whatever has the focus
//! (the composer, a dialog), and lone modifier keys by `on_key`. While a
//! recording is under way the key is the recording's alone; otherwise it
//! goes to the root crate, by scan code, which runs keybinds by it while no
//! other app hears the key, and on to the window as well.

use crate::shortcuts::WindowShortcuts;
use icebreak_rune_composer::commands::WindowCommands;
use icebreak_rune_settings::keybinds::record::WindowKeybindsRecord;
use rune::{App, Key, KeyEvent, Modifier, Mods, PhysicalKeyCode as Code, Tx};
use rune_window::{keyboard::PhysicalKey, platform::scancode::PhysicalKeyExtScancode};

use crate::window::Window;

/// Puts the hooks on the app: lone modifier keys reach `on_key` only once
/// asked for (`modifier_keys`), as push to talk is often one alone.
pub fn hear_keys(app: App<Window>) -> App<Window> {
    app.modifier_keys()
        .on_key_capture(Window::key_down)
        .on_key_up_capture(Window::key_up)
}

pub(crate) trait WindowKeybindsHeard {
    fn key_down(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool;
    /// Whether a keybind the person configured is on this chord, so the
    /// built-in with the same one stays quiet and the toggle cannot run twice.
    fn custom_owns(&self, code: Option<Code>, mods: Mods) -> bool;
    /// A key coming up; a modifier alone comes up by `modifier_key` as well,
    /// which hears it.
    fn key_up(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool;
    /// A modifier key alone, from `on_key`: true when a recording took it.
    fn modifier_key(&mut self, event: &KeyEvent, tx: &Tx) -> bool;
    /// The window lost the focus: its held keys are let go, and a
    /// recording keeps what was held.
    fn keys_lost(&mut self);
    fn keybind_key(&mut self, code: Option<Code>, text: Option<&str>, pressed: bool) -> bool;
}

impl WindowKeybindsHeard for Window {
    fn key_down(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        let repeat = tx.key_repeat();
        self.areas.messages.typed |= matches!(event.key, rune::Key::Text(_));
        #[cfg(feature = "plugins")]
        if self.keybinds.recording.is_none()
            && let Some(code) = tx.physical_key()
        {
            icebreak_rune_plugins_ui::keys::forward(self, event, Some(code), true, repeat);
        }
        if repeat {
            return self.keybinds.recording.is_some();
        }
        crate::away::mark_used();
        if self.keybinds.recording.is_none()
            && event.key == Key::Tab
            && !event.mods.primary()
            && !event.mods.alt
            && self.client.state().viewer.is_none()
            && self.client.state().switcher.is_none()
            && self.client.state().command_draft().is_some()
            && self.step_command_option(event.mods.shift)
        {
            return true;
        }
        if self.keybinds.recording.is_none()
            && event.mods.primary()
            && !event.mods.alt
            && crate::window::keys::chord(event, "v")
        {
            self.try_paste_attachments();
        }
        let text = match &event.key {
            Key::Text(text) => Some(text.as_str()),
            _ => None,
        };
        let base = tx.key_base().map(String::from);
        let code = tx.physical_key();
        let taken = self.keybind_key(code, base.as_deref().or(text), true);
        // A configured keybind on the chord has priority over the built-in.
        taken || (!self.custom_owns(code, event.mods) && self.shortcut_key(event))
    }

    fn custom_owns(&self, code: Option<Code>, mods: Mods) -> bool {
        use icebreak_protocol::keybinds::{Reach, modifier};
        let keybinds = &self.keybinds;
        if keybinds.watched.is_empty() {
            return false;
        }
        let Some(scancode) = code.and_then(|code| PhysicalKey::Code(code).to_scancode()) else {
            return false;
        };
        keybinds.watched.iter().any(|watched| {
            if let Some(status) = &keybinds.status {
                match status.reach {
                    Reach::Asking => return false,
                    Reach::Desktop
                        if !status
                            .given
                            .get(&watched.id)
                            .is_some_and(|keys| !keys.is_empty()) =>
                    {
                        return false;
                    }
                    _ => {}
                }
            }
            let mut has_key = false;
            watched
                .keys
                .keys()
                .iter()
                .all(|key| match modifier(key.scancode) {
                    Some((_, _, "CTRL")) => mods.ctrl,
                    Some((_, _, "SHIFT")) => mods.shift,
                    Some((_, _, "ALT")) => mods.alt,
                    Some((_, _, "LOGO")) => mods.logo,
                    _ => {
                        has_key |= key.scancode == scancode;
                        key.scancode == scancode
                    }
                })
                && has_key
        })
    }

    fn key_up(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if matches!(event.key, Key::Modifier { .. }) {
            return false;
        }
        #[cfg(feature = "plugins")]
        if self.keybinds.recording.is_none()
            && let Some(code) = tx.physical_key()
        {
            icebreak_rune_plugins_ui::keys::forward(self, event, Some(code), false, false);
        }
        self.keybind_key(tx.physical_key(), None, false)
    }

    fn modifier_key(&mut self, event: &KeyEvent, tx: &Tx) -> bool {
        let Key::Modifier { modifier, pressed } = event.key else {
            return false;
        };
        let code = tx.physical_key().or_else(|| modifier_code(modifier));
        self.keybind_key(code, None, pressed)
    }

    fn keys_lost(&mut self) {
        self.record_lost();
        if !self.keybinds.watched.is_empty() {
            self.around.desktop().window_key(None, false);
        }
    }

    fn keybind_key(&mut self, code: Option<Code>, text: Option<&str>, pressed: bool) -> bool {
        let Some(code) = code else {
            return self.keybinds.recording.is_some();
        };
        if self.record_key(code, text, pressed) {
            return true;
        }
        if !self.keybinds.watched.is_empty()
            && let Some(scancode) = PhysicalKey::Code(code).to_scancode()
        {
            self.around.desktop().window_key(Some(scancode), pressed);
        }
        false
    }
}

/// The key a modifier sits on, for a press or release Rune inferred from
/// the modifiers changing, which names no key.
fn modifier_code(modifier: Modifier) -> Option<Code> {
    Some(match modifier {
        Modifier::ShiftLeft => Code::ShiftLeft,
        Modifier::ShiftRight => Code::ShiftRight,
        Modifier::ControlLeft => Code::ControlLeft,
        Modifier::ControlRight => Code::ControlRight,
        Modifier::AltLeft => Code::AltLeft,
        Modifier::AltRight => Code::AltRight,
        Modifier::SuperLeft => Code::SuperLeft,
        Modifier::SuperRight => Code::SuperRight,
        _ => return None,
    })
}
