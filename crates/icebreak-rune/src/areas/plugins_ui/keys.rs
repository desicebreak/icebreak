//! Forwards window key events to plugins that listen (`keys.read`), named as
//! the web names `KeyboardEvent.code` and `KeyboardEvent.key`.

use icebreak_core::application::prelude::*;
use rune::{Key, KeyEvent, Modifier, PhysicalKeyCode as Code};

use icebreak_rune_kit::window::Window;

/// Forwards a key-down or key-up event while focused and a plugin listens.
pub(crate) fn forward(
    w: &mut Window,
    event: &KeyEvent,
    code: Option<Code>,
    down: bool,
    repeat: bool,
) {
    if !w.around.focused || !w.client.app.plugins_hear_keys() {
        return;
    }
    let code_name = code.map_or_else(|| "Unidentified".to_owned(), web_code);
    let key_name = web_key(&event.key);
    w.client
        .app
        .plugins_key(down, &code_name, key_name.as_deref(), down && repeat);
}

pub(crate) fn web_code(code: Code) -> String {
    match code {
        Code::SuperLeft => "MetaLeft".to_owned(),
        Code::SuperRight => "MetaRight".to_owned(),
        other => format!("{other:?}"),
    }
}

pub(crate) fn web_key(key: &Key) -> Option<String> {
    match key {
        Key::Text(_) => None,
        Key::Modifier { modifier, .. } => Some(
            match modifier {
                Modifier::ShiftLeft | Modifier::ShiftRight => "Shift",
                Modifier::ControlLeft | Modifier::ControlRight => "Control",
                Modifier::AltLeft | Modifier::AltRight => "Alt",
                Modifier::SuperLeft | Modifier::SuperRight => "Meta",
                _ => return None,
            }
            .to_owned(),
        ),
        Key::Escape => Some("Escape".to_owned()),
        Key::Enter => Some("Enter".to_owned()),
        Key::Tab => Some("Tab".to_owned()),
        Key::Backspace => Some("Backspace".to_owned()),
        Key::Delete => Some("Delete".to_owned()),
        Key::Home => Some("Home".to_owned()),
        Key::End => Some("End".to_owned()),
        Key::PageUp => Some("PageUp".to_owned()),
        Key::PageDown => Some("PageDown".to_owned()),
        Key::Left => Some("ArrowLeft".to_owned()),
        Key::Right => Some("ArrowRight".to_owned()),
        Key::Up => Some("ArrowUp".to_owned()),
        Key::Down => Some("ArrowDown".to_owned()),
        other => {
            let name = format!("{other:?}");
            (!name.is_empty()).then_some(name)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_meta_and_non_printing_keys_to_web_names() {
        assert_eq!(web_code(Code::SuperLeft), "MetaLeft");
        assert_eq!(web_code(Code::SuperRight), "MetaRight");
        assert_eq!(web_code(Code::KeyA), "KeyA");
        assert_eq!(web_key(&Key::Text("a".into())), None);
        assert_eq!(web_key(&Key::Up), Some("ArrowUp".to_owned()));
        assert_eq!(web_key(&Key::Escape), Some("Escape".to_owned()));
    }
}
