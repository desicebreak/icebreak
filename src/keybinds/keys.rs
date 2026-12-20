//! The keys `handy-keys` hears on Windows and macOS, as keybinds keep them:
//! the crate's key names go to Rune's physical keys and through Rune's scan
//! code tables, so a key is the same scan code that the window records
//! (set 1's on Windows, the virtual key codes on macOS), and Mouse 4 and 5
//! are the reserved codes in the same field.
//!
//! A key the crate has no name for isn't heard in other apps on these
//! systems; X11 hears every key by its raw keycode.

use handy_keys::{Key, KeyEvent, Modifiers};
use icebreak_protocol::keybinds::{MOUSE_4, MOUSE_5};
use rune_window::keyboard::{KeyCode, PhysicalKey, PhysicalKeyExtScancode};

use super::matcher::{Matcher, Out};

#[cfg(test)]
mod tests;

/// What a hook event did to the keys: the key or button that went down or
/// up, and the modifiers the crate says are down, which let go of any this
/// matcher still holds that the crate says are up, as a key-up that never came.
pub(super) fn heard(matcher: &mut Matcher, event: &KeyEvent, out: Out<'_>) {
    let code = match (event.key, event.changed_modifier) {
        (Some(key), _) => scancode(key),
        (None, Some(modifier)) => modifier_scancode(modifier),
        (None, None) => None,
    };
    if let Some(code) = code {
        matcher.key(code, event.is_key_down, out);
    }
    matcher.resync(code, |code| modifier_down(code, event.modifiers), out);
}

/// The code a keybind keeps `key` by: its scan code, or Mouse 4 or 5's; none
/// for a key the system or the crate gives none, and for the buttons a click
/// needs.
fn scancode(key: Key) -> Option<u32> {
    match key {
        Key::MouseX1 => Some(MOUSE_4),
        Key::MouseX2 => Some(MOUSE_5),
        key => key_code(key).and_then(|code| PhysicalKey::Code(code).to_scancode()),
    }
}

/// The side of a modifier that came up or went down, by its scan code.
fn modifier_scancode(changed: Modifiers) -> Option<u32> {
    SIDES
        .iter()
        .find(|(side, _)| changed == *side)
        .and_then(|(_, code)| PhysicalKey::Code(*code).to_scancode())
}

/// Whether the crate says the modifier `code` is a side of is down; true
/// for a key that is no modifier, which it says nothing of.
fn modifier_down(code: u32, held: Modifiers) -> bool {
    SIDES
        .iter()
        .find(|(_, key)| PhysicalKey::Code(*key).to_scancode() == Some(code))
        .is_none_or(|(side, _)| held.contains(*side))
}

/// Each side of each modifier the crate tells, and its key.
const SIDES: [(Modifiers, KeyCode); 8] = [
    (Modifiers::CTRL_LEFT, KeyCode::ControlLeft),
    (Modifiers::CTRL_RIGHT, KeyCode::ControlRight),
    (Modifiers::SHIFT_LEFT, KeyCode::ShiftLeft),
    (Modifiers::SHIFT_RIGHT, KeyCode::ShiftRight),
    (Modifiers::OPT_LEFT, KeyCode::AltLeft),
    (Modifiers::OPT_RIGHT, KeyCode::AltRight),
    (Modifiers::CMD_LEFT, KeyCode::SuperLeft),
    (Modifiers::CMD_RIGHT, KeyCode::SuperRight),
];

/// The physical key a key of the crate is. Its names are macOS': Delete is
/// Backspace and ForwardDelete is Delete.
fn key_code(key: Key) -> Option<KeyCode> {
    Some(match key {
        Key::A => KeyCode::KeyA,
        Key::B => KeyCode::KeyB,
        Key::C => KeyCode::KeyC,
        Key::D => KeyCode::KeyD,
        Key::E => KeyCode::KeyE,
        Key::F => KeyCode::KeyF,
        Key::G => KeyCode::KeyG,
        Key::H => KeyCode::KeyH,
        Key::I => KeyCode::KeyI,
        Key::J => KeyCode::KeyJ,
        Key::K => KeyCode::KeyK,
        Key::L => KeyCode::KeyL,
        Key::M => KeyCode::KeyM,
        Key::N => KeyCode::KeyN,
        Key::O => KeyCode::KeyO,
        Key::P => KeyCode::KeyP,
        Key::Q => KeyCode::KeyQ,
        Key::R => KeyCode::KeyR,
        Key::S => KeyCode::KeyS,
        Key::T => KeyCode::KeyT,
        Key::U => KeyCode::KeyU,
        Key::V => KeyCode::KeyV,
        Key::W => KeyCode::KeyW,
        Key::X => KeyCode::KeyX,
        Key::Y => KeyCode::KeyY,
        Key::Z => KeyCode::KeyZ,
        Key::Num0 => KeyCode::Digit0,
        Key::Num1 => KeyCode::Digit1,
        Key::Num2 => KeyCode::Digit2,
        Key::Num3 => KeyCode::Digit3,
        Key::Num4 => KeyCode::Digit4,
        Key::Num5 => KeyCode::Digit5,
        Key::Num6 => KeyCode::Digit6,
        Key::Num7 => KeyCode::Digit7,
        Key::Num8 => KeyCode::Digit8,
        Key::Num9 => KeyCode::Digit9,
        Key::PlayPause => KeyCode::MediaPlayPause,
        Key::Stop => KeyCode::MediaStop,
        Key::PrevTrack => KeyCode::MediaTrackPrevious,
        Key::NextTrack => KeyCode::MediaTrackNext,
        Key::F1 => KeyCode::F1,
        Key::F2 => KeyCode::F2,
        Key::F3 => KeyCode::F3,
        Key::F4 => KeyCode::F4,
        Key::F5 => KeyCode::F5,
        Key::F6 => KeyCode::F6,
        Key::F7 => KeyCode::F7,
        Key::F8 => KeyCode::F8,
        Key::F9 => KeyCode::F9,
        Key::F10 => KeyCode::F10,
        Key::F11 => KeyCode::F11,
        Key::F12 => KeyCode::F12,
        Key::F13 => KeyCode::F13,
        Key::F14 => KeyCode::F14,
        Key::F15 => KeyCode::F15,
        Key::F16 => KeyCode::F16,
        Key::F17 => KeyCode::F17,
        Key::F18 => KeyCode::F18,
        Key::F19 => KeyCode::F19,
        Key::F20 => KeyCode::F20,
        Key::F21 => KeyCode::F21,
        Key::F22 => KeyCode::F22,
        Key::F23 => KeyCode::F23,
        Key::F24 => KeyCode::F24,
        Key::Space => KeyCode::Space,
        Key::Return => KeyCode::Enter,
        Key::Tab => KeyCode::Tab,
        Key::Escape => KeyCode::Escape,
        Key::Delete => KeyCode::Backspace,
        Key::ForwardDelete => KeyCode::Delete,
        Key::Insert => KeyCode::Insert,
        Key::Pause => KeyCode::Pause,
        Key::Home => KeyCode::Home,
        Key::End => KeyCode::End,
        Key::PageUp => KeyCode::PageUp,
        Key::PageDown => KeyCode::PageDown,
        Key::LeftArrow => KeyCode::ArrowLeft,
        Key::RightArrow => KeyCode::ArrowRight,
        Key::UpArrow => KeyCode::ArrowUp,
        Key::DownArrow => KeyCode::ArrowDown,
        Key::Minus => KeyCode::Minus,
        Key::Equal => KeyCode::Equal,
        Key::LeftBracket => KeyCode::BracketLeft,
        Key::RightBracket => KeyCode::BracketRight,
        Key::Backslash => KeyCode::Backslash,
        Key::Semicolon => KeyCode::Semicolon,
        Key::Quote => KeyCode::Quote,
        Key::Comma => KeyCode::Comma,
        Key::Period => KeyCode::Period,
        Key::Slash => KeyCode::Slash,
        Key::Grave => KeyCode::Backquote,
        Key::Section => KeyCode::IntlBackslash,
        Key::JisYen => KeyCode::IntlYen,
        Key::JisUnderscore => KeyCode::IntlRo,
        Key::JisEisu => KeyCode::Lang2,
        Key::JisKana => KeyCode::Lang1,
        Key::Keypad0 => KeyCode::Numpad0,
        Key::Keypad1 => KeyCode::Numpad1,
        Key::Keypad2 => KeyCode::Numpad2,
        Key::Keypad3 => KeyCode::Numpad3,
        Key::Keypad4 => KeyCode::Numpad4,
        Key::Keypad5 => KeyCode::Numpad5,
        Key::Keypad6 => KeyCode::Numpad6,
        Key::Keypad7 => KeyCode::Numpad7,
        Key::Keypad8 => KeyCode::Numpad8,
        Key::Keypad9 => KeyCode::Numpad9,
        Key::KeypadDecimal => KeyCode::NumpadDecimal,
        Key::KeypadMultiply => KeyCode::NumpadMultiply,
        Key::KeypadPlus => KeyCode::NumpadAdd,
        Key::KeypadClear => KeyCode::NumpadClear,
        Key::KeypadDivide => KeyCode::NumpadDivide,
        Key::KeypadEnter => KeyCode::NumpadEnter,
        Key::KeypadMinus => KeyCode::NumpadSubtract,
        Key::KeypadEquals => KeyCode::NumpadEqual,
        Key::KeypadComma => KeyCode::NumpadComma,
        Key::CapsLock => KeyCode::CapsLock,
        Key::ScrollLock => KeyCode::ScrollLock,
        Key::NumLock => KeyCode::NumLock,
        Key::PrintScreen => KeyCode::PrintScreen,
        Key::ContextMenu => KeyCode::ContextMenu,
        // The dictation key has none, and the buttons a click needs are no
        // keybinds: only the side buttons are.
        _ => return None,
    })
}
