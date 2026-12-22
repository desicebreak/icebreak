//! Writing on a phone (390×844): the composer's row, Return and Send, Back
//! after typing, and the sign-in fields above the on-screen keyboard.

use icebreak_model::network::Network;
use rune::{BackGestureEvent, Ime, Key, KeyEvent, Mods, Runtime};

use super::{menu, mobile_nav::back, mobile_nav::phone, press, settled, signed_out};
use crate::window::Window;
use icebreak_rune_kit::window_mobile::Pane;

fn frames(runtime: &mut Runtime<Window>) {
    runtime.invalidate();
    for _ in 0..8 {
        runtime.frame(1.0 / 60.0);
    }
}

fn rect(runtime: &Runtime<Window>, key: &str) -> Option<[f32; 4]> {
    runtime
        .elements()
        .iter()
        .find(|e| !e.exiting && e.key.as_deref() == Some(key))
        .map(|e| e.rect)
}

#[track_caller]
fn at(runtime: &Runtime<Window>, key: &str) -> [f32; 4] {
    rect(runtime, key).unwrap_or_else(|| panic!("no element {key}"))
}

/// The preview's first channel, its composer focused.
fn writing() -> Runtime<Window> {
    let mut runtime = phone();
    press(&mut runtime, "row");
    frames(&mut runtime);
    press(&mut runtime, "composer");
    frames(&mut runtime);
    runtime
}

fn enter(runtime: &mut Runtime<Window>, shift: bool) {
    runtime.key(KeyEvent {
        key: Key::Enter,
        mods: Mods {
            shift,
            ..Mods::default()
        },
    });
    frames(runtime);
}

/// What the on-screen keyboard's Return does: it commits a new line.
fn on_screen_return(runtime: &mut Runtime<Window>) {
    runtime.ime(Ime::Commit("\n".into()));
    frames(runtime);
}

fn put(runtime: &mut Runtime<Window>, words: &str) {
    runtime.paste(words);
    frames(runtime);
}

fn last_body(runtime: &Runtime<Window>) -> String {
    let state = runtime.state.client.state();
    state.messages.last().expect("a message").body.clone()
}

#[test]
fn an_empty_composer_is_a_plus_the_field_and_the_emoji() {
    let runtime = writing();
    let [.., field_width, field_height] = at(&runtime, "composer");
    assert!(field_width >= 230.0, "the field is {field_width} wide");
    assert!(field_height >= 44.0);
    for key in ["composer/tools-toggle", "composer/emoji-toggle"] {
        let [x, _, width, height] = at(&runtime, key);
        assert!(width >= 44.0 && height >= 44.0, "{key}: {width}×{height}");
        assert!(x >= 0.0 && x + width <= 390.0, "{key} at {x}");
    }
    for key in ["composer/gif", "composer/sticker", "composer/send"] {
        assert!(rect(&runtime, key).is_none(), "{key} beside the field");
    }
}

#[test]
fn what_left_the_row_is_in_the_plus() {
    let mut runtime = writing();
    press(&mut runtime, "composer/tools-toggle");
    frames(&mut runtime);
    for key in ["composer/gif", "composer/sticker"] {
        let [_, y, _, height] = at(&runtime, key);
        assert!(height >= 44.0, "{key} is {height} tall");
        assert!(y >= 0.0 && y + height <= 844.0, "{key} at {y}");
    }
}
