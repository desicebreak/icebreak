use handy_keys::{Key, KeyEvent, Modifiers};
use icebreak_protocol::keybinds::{Action, MOUSE_4, MOUSE_5, Shortcut, Watched};
use rune_window::keyboard::{KeyCode, PhysicalKey, PhysicalKeyExtScancode};

use super::*;

fn code(key: KeyCode) -> u32 {
    PhysicalKey::Code(key).to_scancode().expect("a scan code")
}

#[test]
fn the_crates_keys_are_the_scan_codes_the_window_records() {
    assert_eq!(scancode(Key::V), Some(code(KeyCode::KeyV)));
    assert_eq!(scancode(Key::Num0), Some(code(KeyCode::Digit0)));
    assert_eq!(scancode(Key::F13), Some(code(KeyCode::F13)));
    assert_eq!(scancode(Key::Space), Some(code(KeyCode::Space)));
    assert_eq!(scancode(Key::Grave), Some(code(KeyCode::Backquote)));
    assert_eq!(scancode(Key::KeypadEnter), Some(code(KeyCode::NumpadEnter)));
    // The crate's names are macOS': Delete is Backspace.
    assert_eq!(scancode(Key::Delete), Some(code(KeyCode::Backspace)));
    assert_eq!(scancode(Key::ForwardDelete), Some(code(KeyCode::Delete)));
}

#[test]
fn the_side_buttons_are_mouse_4_and_5_and_no_other_button_is_a_keybind() {
    assert_eq!(scancode(Key::MouseX1), Some(MOUSE_4));
    assert_eq!(scancode(Key::MouseX2), Some(MOUSE_5));
    for button in [Key::MouseLeft, Key::MouseRight, Key::MouseMiddle] {
        assert_eq!(scancode(button), None, "{button:?} is clicking");
    }
}

#[test]
fn a_key_with_no_physical_key_is_not_heard() {
    assert_eq!(scancode(Key::Dictation), None);
}

#[test]
fn each_side_of_a_modifier_is_its_own_key() {
    let sides = [
        (Modifiers::CTRL_LEFT, KeyCode::ControlLeft),
        (Modifiers::CTRL_RIGHT, KeyCode::ControlRight),
        (Modifiers::SHIFT_LEFT, KeyCode::ShiftLeft),
        (Modifiers::SHIFT_RIGHT, KeyCode::ShiftRight),
        (Modifiers::OPT_LEFT, KeyCode::AltLeft),
        (Modifiers::OPT_RIGHT, KeyCode::AltRight),
        (Modifiers::CMD_LEFT, KeyCode::SuperLeft),
        (Modifiers::CMD_RIGHT, KeyCode::SuperRight),
    ];
    for (side, key) in sides {
        assert_eq!(modifier_scancode(side), Some(code(key)), "{side:?}");
    }
    // Two at once is no side.
    assert_eq!(modifier_scancode(Modifiers::CTRL), None);
    assert_eq!(modifier_scancode(Modifiers::FN), None);
}

#[test]
fn a_modifier_is_down_as_the_crate_says_and_other_keys_are_never_let_go() {
    let held = Modifiers::CTRL_RIGHT | Modifiers::SHIFT_LEFT;
    assert!(modifier_down(code(KeyCode::ControlRight), held));
    assert!(modifier_down(code(KeyCode::ShiftLeft), held));
    assert!(!modifier_down(code(KeyCode::ControlLeft), held));
    assert!(!modifier_down(
        code(KeyCode::ShiftRight),
        Modifiers::empty()
    ));
    assert!(modifier_down(code(KeyCode::KeyV), Modifiers::empty()));
}

fn watched(action: Action, keys: &[u32]) -> Watched {
    Watched {
        id: "id".into(),
        action,
        keys: Shortcut::new(
            keys.iter()
                .map(|&scancode| icebreak_protocol::keybinds::Key {
                    scancode,
                    name: scancode.to_string(),
                    trigger: None,
                })
                .collect(),
        )
        .unwrap(),
    }
}

fn key_event(key: Key, down: bool, modifiers: Modifiers) -> KeyEvent {
    KeyEvent {
        modifiers,
        key: Some(key),
        is_key_down: down,
        changed_modifier: None,
    }
}

fn modifier_event(changed: Modifiers, down: bool, modifiers: Modifiers) -> KeyEvent {
    KeyEvent {
        modifiers,
        key: None,
        is_key_down: down,
        changed_modifier: Some(changed),
    }
}

fn hear(matcher: &mut Matcher, event: KeyEvent) -> Vec<(Action, bool)> {
    let mut said = Vec::new();
    heard(matcher, &event, &mut |action, down| {
        said.push((action, down));
    });
    said
}

#[test]
fn a_modifier_alone_holds_push_to_talk_by_the_side_the_crate_names() {
    let right = Modifiers::CTRL_RIGHT;
    let mut matcher = Matcher::new(&[watched(Action::PushToTalk, &[code(KeyCode::ControlRight)])]);
    let left = modifier_event(Modifiers::CTRL_LEFT, true, Modifiers::CTRL_LEFT);
    assert_eq!(hear(&mut matcher, left), []);
    let down = modifier_event(right, true, Modifiers::CTRL_LEFT | right);
    assert_eq!(hear(&mut matcher, down), [(Action::PushToTalk, true)]);
    let up = modifier_event(right, false, Modifiers::CTRL_LEFT);
    assert_eq!(hear(&mut matcher, up), [(Action::PushToTalk, false)]);
}

#[test]
fn a_mouse_button_and_a_key_in_a_combination_hold_together() {
    let mut matcher = Matcher::new(&[watched(Action::PushToMute, &[code(KeyCode::KeyV), MOUSE_4])]);
    assert_eq!(
        hear(&mut matcher, key_event(Key::V, true, Modifiers::empty())),
        []
    );
    assert_eq!(
        hear(
            &mut matcher,
            key_event(Key::MouseX1, true, Modifiers::empty())
        ),
        [(Action::PushToMute, true)]
    );
    assert_eq!(
        hear(
            &mut matcher,
            key_event(Key::MouseX1, false, Modifiers::empty())
        ),
        [(Action::PushToMute, false)]
    );
}

#[test]
fn a_release_the_crate_never_sent_is_let_go_by_the_modifiers_it_says_are_down() {
    let right = Modifiers::CTRL_RIGHT;
    let mut matcher = Matcher::new(&[watched(Action::PushToTalk, &[code(KeyCode::ControlRight)])]);
    hear(&mut matcher, modifier_event(right, true, right));
    // Another key arrives, and the crate says no modifier is down.
    let said = hear(&mut matcher, key_event(Key::B, true, Modifiers::empty()));
    assert_eq!(said, [(Action::PushToTalk, false)]);
}

#[test]
fn keys_that_are_not_bound_say_nothing() {
    let mut matcher = Matcher::new(&[watched(Action::PushToTalk, &[code(KeyCode::KeyV)])]);
    assert_eq!(
        hear(&mut matcher, key_event(Key::B, true, Modifiers::empty())),
        []
    );
    assert_eq!(
        hear(
            &mut matcher,
            key_event(Key::Dictation, true, Modifiers::empty())
        ),
        []
    );
    let click = key_event(Key::MouseLeft, true, Modifiers::empty());
    assert_eq!(hear(&mut matcher, click), []);
}
