//! The keyboard through the messages: Alt+Up from the composer, the arrows,
//! Home and End, the menu's letters, Escape.

use icebreak_core::application::Compose;
use rune::{Key, KeyEvent, Mods, Runtime};

use super::{press, preview};
use crate::window::Window;
use icebreak_rune_timeline::message_keys::keyed;

fn key(runtime: &mut Runtime<Window>, key: Key, mods: Mods) {
    runtime.key(KeyEvent { key, mods });
    for _ in 0..3 {
        runtime.frame(1.0 / 60.0);
    }
}

fn plain() -> Mods {
    Mods::default()
}

fn stepped(runtime: &Runtime<Window>) -> Option<usize> {
    let messages = &runtime.state.client.state().messages;
    messages.iter().position(|m| keyed(&runtime.state, &m.item))
}

fn in_the_composer() -> Runtime<Window> {
    let mut runtime = preview();
    for _ in 0..4 {
        runtime.frame(1.0 / 60.0);
    }
    press(&mut runtime, "composer");
    runtime
}

#[test]
fn alt_up_steps_into_the_newest_and_the_arrows_and_escape_move_through() {
    let mut runtime = in_the_composer();
    let last = runtime.state.client.state().messages.len() - 1;
    assert!(last >= 2, "the preview has a few messages");
    assert_eq!(stepped(&runtime), None);
    key(
        &mut runtime,
        Key::Up,
        Mods {
            alt: true,
            ..plain()
        },
    );
    assert_eq!(stepped(&runtime), Some(last), "the newest is lit");
    key(&mut runtime, Key::Up, plain());
    assert_eq!(stepped(&runtime), Some(last - 1));
    key(&mut runtime, Key::Down, plain());
    key(&mut runtime, Key::Down, plain());
    assert_eq!(stepped(&runtime), Some(last), "the end holds");
    key(&mut runtime, Key::Home, plain());
    assert_eq!(stepped(&runtime), Some(0));
    key(&mut runtime, Key::End, plain());
    assert_eq!(stepped(&runtime), Some(last));
    key(&mut runtime, Key::Escape, plain());
    assert_eq!(stepped(&runtime), None, "Escape goes back to the composer");
}

#[test]
fn a_letter_does_what_the_menus_row_does_and_enter_opens_the_menu() {
    let mut runtime = in_the_composer();
    key(
        &mut runtime,
        Key::Up,
        Mods {
            alt: true,
            ..plain()
        },
    );
    let item = runtime
        .state
        .client
        .state()
        .messages
        .last()
        .expect("a message")
        .item
        .clone();
    key(&mut runtime, Key::Enter, plain());
    assert!(
        runtime.state.areas.messages.menu.is_some(),
        "Enter opens its menu"
    );
    key(&mut runtime, Key::Escape, plain());
    assert!(runtime.state.areas.messages.menu.is_none());
    assert_eq!(
        stepped(&runtime),
        Some(runtime.state.client.state().messages.len() - 1)
    );
    key(&mut runtime, Key::Text("r".into()), plain());
    assert!(
        matches!(
            runtime.state.client.state().compose(),
            Some(Compose::Reply { .. })
        ),
        "R replies to {item}"
    );
    assert_eq!(
        stepped(&runtime),
        None,
        "and the keys go back to the composer"
    );
}
