//! Recording a keybind's keys in Settings: while one is recorded, every key
//! goes to the core's `Recorder` and nothing else hears it, and the
//! keybinds rest; the keys are kept once all are up again. A key is kept as
//! its scan code (evdev's on Linux, set 1's on Windows), its name as
//! Settings shows it, and on Linux its keysym, which the desktop portal
//! takes, as the iced window records them.

use crate::areas::settings::keybinds::WindowKeybinds;
use icebreak_core::keybinds::{Key, Recorder, Shortcut};
use rune::PhysicalKeyCode as Code;
use rune_window::{keyboard::PhysicalKey, platform::scancode::PhysicalKeyExtScancode};

pub use icebreak_rune_kit::ui::keybinds::Recording;
pub use icebreak_rune_kit::ui::keybinds::Target;
use icebreak_rune_kit::window::Window;

pub(crate) trait WindowKeybindsRecord {
    /// Starts recording `target`'s keys, or stops without keeping any.
    fn record(&mut self, target: Option<Target>);
    /// While recording, every key goes to it: true, so nothing else hears
    /// it. Escape alone stops without keeping it.
    fn record_key(&mut self, code: Code, text: Option<&str>, pressed: bool) -> bool;
    /// The window lost the focus mid-recording: what was held is kept.
    fn record_lost(&mut self);
    fn recorded(&mut self, done: Option<Shortcut>);
    fn keep_keys(&mut self, target: Target, keys: Shortcut);
}

impl WindowKeybindsRecord for Window {
    fn record(&mut self, target: Option<Target>) {
        self.keybinds.recording = target.map(|target| Recording {
            target,
            recorder: Recorder::default(),
        });
        self.around.desktop().pause_keybinds(target.is_some());
    }

    fn record_key(&mut self, code: Code, text: Option<&str>, pressed: bool) -> bool {
        let Some(recording) = &mut self.keybinds.recording else {
            return false;
        };
        if code == Code::Escape && pressed && recording.recorder.is_empty() {
            self.record(None);
            return true;
        }
        let done = recorded_key(code, text).and_then(|key| recording.recorder.key(key, pressed));
        self.recorded(done);
        true
    }

    fn record_lost(&mut self) {
        let done = self
            .keybinds
            .recording
            .as_mut()
            .and_then(|recording| recording.recorder.finish());
        self.recorded(done);
    }

    fn recorded(&mut self, done: Option<Shortcut>) {
        let Some(keys) = done else {
            return;
        };
        if let Some(recording) = &self.keybinds.recording {
            let target = recording.target;
            self.record(None);
            self.keep_keys(target, keys);
        }
    }

    fn keep_keys(&mut self, target: Target, keys: Shortcut) {
        match target {
            Target::Talk => self.prefs.set_push_to_talk_key(Some(keys)),
            Target::Binding(id) => self.prefs.change_keybind(id, |binding| {
                binding.keys = Some(keys);
            }),
        }
        self.watch_keybinds();
    }
}

/// A key as a keybind keeps it, from the key pressed or let go and the
/// text it typed; none for a key with no scan code.
pub fn recorded_key(code: Code, text: Option<&str>) -> Option<Key> {
    let scancode = PhysicalKey::Code(code).to_scancode()?;
    let (name, trigger) = describe(code, text);
    Some(Key {
        scancode,
        name,
        trigger: trigger.filter(|_| cfg!(target_os = "linux")),
    })
}

/// The key's name ("V", "Right Ctrl", "Numpad 1") and its keysym name, as
/// the XDG shortcuts specification writes a trigger.
fn describe(code: Code, text: Option<&str>) -> (String, Option<String>) {
    let both = |name: &str, keysym: &str| (name.to_owned(), Some(keysym.to_owned()));
    match code {
        Code::ControlLeft => both("Left Ctrl", "Control_L"),
        Code::ControlRight => both("Right Ctrl", "Control_R"),
        Code::ShiftLeft => both("Left Shift", "Shift_L"),
        Code::ShiftRight => both("Right Shift", "Shift_R"),
        Code::AltLeft => both("Left Alt", "Alt_L"),
        Code::AltRight => both("Right Alt", "Alt_R"),
        Code::SuperLeft => both("Left Super", "Super_L"),
        Code::SuperRight => both("Right Super", "Super_R"),
        Code::CapsLock => both("CapsLock", "Caps_Lock"),
        Code::ScrollLock => both("ScrollLock", "Scroll_Lock"),
        Code::NumLock => both("NumLock", "Num_Lock"),
        Code::PageUp => both("PageUp", "Prior"),
        Code::PageDown => both("PageDown", "Next"),
        Code::Space => both("Space", "space"),
        Code::Enter => both("Enter", "Return"),
        Code::Backspace => both("Backspace", "BackSpace"),
        Code::ArrowUp => both("Up", "Up"),
        Code::ArrowDown => both("Down", "Down"),
        Code::ArrowLeft => both("Left", "Left"),
        Code::ArrowRight => both("Right", "Right"),
        Code::ContextMenu => both("ContextMenu", "Menu"),
        Code::Tab
        | Code::Insert
        | Code::Delete
        | Code::Home
        | Code::End
        | Code::Pause
        | Code::Escape => {
            let name = format!("{code:?}");
            (name.clone(), Some(name))
        }
        _ => {
            let name = format!("{code:?}");
            if name.starts_with('F') && name[1..].parse::<u8>().is_ok() {
                return (name.clone(), Some(name));
            }
            if let Some(rest) = name.strip_prefix("Numpad") {
                return match rest.parse::<u8>() {
                    Ok(digit) => (format!("Numpad {digit}"), Some(format!("KP_{digit}"))),
                    Err(_) => (format!("Numpad {rest}"), None),
                };
            }
            // The character the layout types, else the key's place on a US
            // keyboard: A to Z and 0 to 9.
            let typed = text
                .filter(|text| text.chars().count() == 1)
                .and_then(|text| text.chars().next())
                .filter(|char| !char.is_control());
            let char = typed.or_else(|| {
                let place = name
                    .strip_prefix("Key")
                    .or_else(|| name.strip_prefix("Digit"))?;
                let mut chars = place.chars();
                let char = chars.next()?.to_ascii_lowercase();
                chars.next().is_none().then_some(char)
            });
            match char {
                Some(char) => {
                    let keysym = xkeysym::Keysym::from_char(char)
                        .name()
                        .map(|name| name.strip_prefix("XK_").unwrap_or(name).to_owned());
                    (char.to_uppercase().collect(), keysym)
                }
                None => (name, None),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_named_as_the_iced_window_names_them() {
        assert_eq!(
            describe(Code::KeyV, Some("v")),
            ("V".into(), Some("v".into()))
        );
        assert_eq!(
            describe(Code::KeyQ, Some("a")).0,
            "A",
            "the layout's letter"
        );
        assert_eq!(describe(Code::KeyM, None), ("M".into(), Some("m".into())));
        assert_eq!(
            describe(Code::ControlRight, None),
            ("Right Ctrl".into(), Some("Control_R".into()))
        );
        assert_eq!(
            describe(Code::Numpad1, None),
            ("Numpad 1".into(), Some("KP_1".into()))
        );
        assert_eq!(
            describe(Code::F12, None),
            ("F12".into(), Some("F12".into()))
        );
        assert_eq!(describe(Code::PageDown, None).1.as_deref(), Some("Next"));
    }
}
