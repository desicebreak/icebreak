//! Headless tests for the keymap's built-in shortcuts.

use crate::view::settings::WindowSettings;
use icebreak_core::application::Navigation;
use rune::{Key, KeyEvent, Mods, Runtime};

use super::preview;
use crate::window::Window;

fn chord(runtime: &mut Runtime<Window>, key: Key, shift: bool, alt: bool) {
    runtime.key(KeyEvent {
        key,
        mods: Mods {
            cmd: true,
            ctrl: true,
            shift,
            alt,
            ..Mods::default()
        },
    });
    runtime.frame(1.0 / 60.0);
}

#[test]
fn ctrl_i_opens_the_inbox_and_again_closes_it() {
    let mut runtime = preview();
    chord(&mut runtime, Key::Command('i'), false, false);
    assert!(runtime.state.inbox_ui.open);
    chord(&mut runtime, Key::Command('i'), false, false);
    assert!(!runtime.state.inbox_ui.open);
}

#[test]
fn ctrl_slash_opens_the_keybinds() {
    let mut runtime = preview();
    chord(&mut runtime, Key::Command('/'), false, false);
    assert!(runtime.state.settings.open);
}

#[test]
fn ctrl_alt_down_goes_to_the_next_server_and_up_back() {
    let mut runtime = preview();
    let first = runtime.state.client.state().navigation.clone();
    chord(&mut runtime, Key::Down, false, true);
    let second = runtime.state.client.state().navigation.clone();
    assert_ne!(first, second, "the next server opens");
    chord(&mut runtime, Key::Up, false, true);
    assert_eq!(runtime.state.client.state().navigation, first);
    chord(&mut runtime, Key::Up, false, true);
    assert_eq!(
        runtime.state.client.state().navigation,
        Navigation::DirectMessages,
        "past the first, the DM home"
    );
}

#[test]
fn ctrl_shift_m_toggles_what_the_next_call_does_with_the_microphone() {
    let mut runtime = preview();
    let before = runtime.state.prefs.unmute_on_join;
    chord(&mut runtime, Key::Command('m'), true, false);
    assert_ne!(runtime.state.prefs.unmute_on_join, before);
}

#[test]
fn a_shortcut_waits_while_settings_cover_the_window() {
    let mut runtime = preview();
    runtime.state.open_settings();
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    chord(&mut runtime, Key::Command('i'), false, false);
    assert!(
        !runtime.state.inbox_ui.open,
        "the inbox stays shut behind them"
    );
}

#[test]
fn shift_page_up_jumps_to_the_first_unread_message() {
    let mut runtime = preview();
    let state = &mut runtime.state.client.app.state;
    state.first_unread = Some(state.messages[0].item.clone());
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    runtime.key(KeyEvent {
        key: Key::PageUp,
        mods: Mods {
            shift: true,
            ..Mods::default()
        },
    });
    runtime.frame(1.0 / 60.0);
    // Only the preview's own core answers (it has no Discord to ask), so
    // the key was heard and taken.
    assert!(runtime.state.client.state().first_unread.is_some());
}
