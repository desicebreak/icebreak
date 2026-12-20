//! Rune delivers a Ctrl chord as `Key::Command(c)`, not `Key::Text`: the
//! window's own Ctrl+K and Ctrl+, take that form.

use rune::{Key, KeyEvent, Mods, Runtime};

use super::preview;
use crate::window::Window;

fn ctrl(runtime: &mut Runtime<Window>, key: Key) {
    runtime.key(KeyEvent {
        key,
        mods: Mods {
            cmd: true,
            ctrl: true,
            ..Mods::default()
        },
    });
    runtime.frame(1.0 / 60.0);
}

#[test]
fn ctrl_k_opens_and_closes_the_switcher_as_a_command_key() {
    let mut runtime = preview();
    assert!(runtime.state.client.state().switcher.is_none());
    ctrl(&mut runtime, Key::Command('k'));
    assert!(runtime.state.client.state().switcher.is_some());
    ctrl(&mut runtime, Key::Command('k'));
    assert!(runtime.state.client.state().switcher.is_none());
}

#[test]
fn ctrl_comma_opens_settings_as_a_command_key() {
    let mut runtime = preview();
    assert!(!runtime.state.settings.open);
    ctrl(&mut runtime, Key::Command(','));
    assert!(runtime.state.settings.open);
}

#[test]
fn the_chord_check_takes_the_command_and_the_text_form() {
    let event = |key| KeyEvent {
        key,
        mods: Mods::default(),
    };
    assert!(crate::window::keys::chord(&event(Key::Command('k')), "k"));
    assert!(crate::window::keys::chord(&event(Key::Command('K')), "k"));
    assert!(crate::window::keys::chord(
        &event(Key::Text("K".into())),
        "k"
    ));
    assert!(!crate::window::keys::chord(&event(Key::Command('j')), "k"));
    assert!(!crate::window::keys::chord(&event(Key::Up), "k"));
}
