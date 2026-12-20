use std::sync::Mutex;

use icebreak_protocol::keybinds::{Key, MOUSE_4, Shortcut};

use super::*;

// Scan codes on each platform: a letter, and Ctrl and Shift's two sides.
#[cfg(target_os = "linux")]
const KEYS: Codes = Codes {
    v: 47,
    m: 50,
    d: 32,
    ctrl: [29, 97],
    shift: [42, 54],
};
#[cfg(windows)]
const KEYS: Codes = Codes {
    v: 0x2F,
    m: 0x32,
    d: 0x20,
    ctrl: [0x1D, 0xE01D],
    shift: [0x2A, 0x36],
};
#[cfg(target_os = "macos")]
const KEYS: Codes = Codes {
    v: 0x09,
    m: 0x2E,
    d: 0x02,
    ctrl: [0x3B, 0x3E],
    shift: [0x38, 0x3C],
};

struct Codes {
    v: u32,
    m: u32,
    d: u32,
    ctrl: [u32; 2],
    shift: [u32; 2],
}

/// Keybinds read the one flag that pauses them, so a test that pauses them
/// goes alone: each takes this first.
static SERIAL: Mutex<()> = Mutex::new(());

fn serial() -> std::sync::MutexGuard<'static, ()> {
    SERIAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn watched(id: &str, action: Action, keys: &[u32]) -> Watched {
    Watched {
        id: id.into(),
        action,
        keys: Shortcut::new(
            keys.iter()
                .map(|&scancode| Key {
                    scancode,
                    name: scancode.to_string(),
                    trigger: None,
                })
                .collect(),
        )
        .unwrap(),
    }
}

/// What a matcher said, in order: each keybind's action and whether it went
/// down.
#[derive(Default)]
struct Said(Vec<(Action, bool)>);

impl Said {
    fn key(&mut self, matcher: &mut Matcher, code: u32, down: bool) {
        matcher.key(code, down, &mut |action, down| self.0.push((action, down)));
    }

    fn take(&mut self) -> Vec<(Action, bool)> {
        std::mem::take(&mut self.0)
    }
}

#[test]
fn push_to_talk_holds_while_its_key_is_down() {
    let _serial = serial();
    let mut matcher = Matcher::new(&[watched("talk", Action::PushToTalk, &[KEYS.v])]);
    let mut said = Said::default();
    said.key(&mut matcher, KEYS.v, true);
    assert_eq!(said.take(), [(Action::PushToTalk, true)]);
    assert!(matcher.holding(Action::PushToTalk));
    said.key(&mut matcher, KEYS.v, false);
    assert_eq!(said.take(), [(Action::PushToTalk, false)]);
    assert!(!matcher.holding(Action::PushToTalk));
}

#[test]
fn a_key_going_down_again_is_a_repeat_and_a_toggle_happens_once_a_press() {
    let _serial = serial();
    let mut matcher = Matcher::new(&[watched("mute", Action::ToggleMute, &[KEYS.m])]);
    let mut said = Said::default();
    said.key(&mut matcher, KEYS.m, true);
    said.key(&mut matcher, KEYS.m, true);
    said.key(&mut matcher, KEYS.m, true);
    said.key(&mut matcher, KEYS.m, false);
    said.key(&mut matcher, KEYS.m, false);
    assert_eq!(said.take(), [(Action::ToggleMute, true)]);
    said.key(&mut matcher, KEYS.m, true);
    assert_eq!(said.take(), [(Action::ToggleMute, true)], "the next press");
}

#[test]
fn a_combination_fires_as_its_last_key_goes_down_with_the_others_held() {
    let _serial = serial();
    let [left, right] = KEYS.ctrl;
    let mut matcher = Matcher::new(&[watched("mute", Action::ToggleMute, &[left, KEYS.m])]);
    let mut said = Said::default();
    said.key(&mut matcher, KEYS.m, true);
    assert_eq!(said.take(), [], "M alone");
    said.key(&mut matcher, KEYS.m, false);
    // Either side of a modifier holds it in a combination.
    said.key(&mut matcher, right, true);
    said.key(&mut matcher, KEYS.m, true);
    assert_eq!(said.take(), [(Action::ToggleMute, true)]);
    said.key(&mut matcher, KEYS.m, false);
    said.key(&mut matcher, right, false);
    said.key(&mut matcher, left, true);
    said.key(&mut matcher, KEYS.m, true);
    assert_eq!(said.take(), [(Action::ToggleMute, true)]);
}

#[test]
fn a_held_combination_lets_go_as_any_of_its_keys_comes_up() {
    let _serial = serial();
    let [left, _] = KEYS.ctrl;
    let mut matcher = Matcher::new(&[watched("talk", Action::PushToTalk, &[left, KEYS.v])]);
    let mut said = Said::default();
    said.key(&mut matcher, left, true);
    said.key(&mut matcher, KEYS.v, true);
    assert_eq!(said.take(), [(Action::PushToTalk, true)]);
    said.key(&mut matcher, left, false);
    assert_eq!(said.take(), [(Action::PushToTalk, false)]);
    // The other key coming up afterwards says nothing more.
    said.key(&mut matcher, KEYS.v, false);
    assert_eq!(said.take(), []);
}

#[test]
fn other_keys_held_as_well_dont_stop_push_to_talk() {
    let _serial = serial();
    let mut matcher = Matcher::new(&[watched("talk", Action::PushToTalk, &[KEYS.v])]);
    let mut said = Said::default();
    said.key(&mut matcher, KEYS.d, true);
    said.key(&mut matcher, KEYS.v, true);
    assert_eq!(said.take(), [(Action::PushToTalk, true)], "D isn't bound");
}

#[test]
fn a_toggle_gives_way_to_one_that_holds_all_its_keys_and_more() {
    let _serial = serial();
    let (ctrl, shift) = (KEYS.ctrl[0], KEYS.shift[0]);
    let mut matcher = Matcher::new(&[
        watched("deafen", Action::ToggleDeafen, &[ctrl, KEYS.d]),
        watched("mute", Action::ToggleMute, &[ctrl, shift, KEYS.d]),
    ]);
    let mut said = Said::default();
    for code in [ctrl, shift, KEYS.d] {
        said.key(&mut matcher, code, true);
    }
    assert_eq!(said.take(), [(Action::ToggleMute, true)]);
    for code in [KEYS.d, shift, ctrl] {
        said.key(&mut matcher, code, false);
    }
    said.key(&mut matcher, ctrl, true);
    said.key(&mut matcher, KEYS.d, true);
    assert_eq!(said.take(), [(Action::ToggleDeafen, true)], "without Shift");
}

#[test]
fn a_holding_keybind_always_holds() {
    let _serial = serial();
    let (ctrl, shift) = (KEYS.ctrl[0], KEYS.shift[0]);
    let mut matcher = Matcher::new(&[
        watched("talk", Action::PushToTalk, &[ctrl, KEYS.d]),
        watched("mute", Action::ToggleMute, &[ctrl, shift, KEYS.d]),
    ]);
    let mut said = Said::default();
    for code in [ctrl, shift, KEYS.d] {
        said.key(&mut matcher, code, true);
    }
    assert_eq!(
        said.take(),
        [(Action::PushToTalk, true), (Action::ToggleMute, true)]
    );
}

#[test]
fn two_push_to_talk_keybinds_hold_until_both_are_up() {
    let _serial = serial();
    let mut matcher = Matcher::new(&[
        watched("one", Action::PushToTalk, &[KEYS.v]),
        watched("two", Action::PushToTalk, &[KEYS.m]),
    ]);
    let mut said = Said::default();
    said.key(&mut matcher, KEYS.v, true);
    said.key(&mut matcher, KEYS.m, true);
    assert_eq!(said.take(), [(Action::PushToTalk, true)], "told once");
    said.key(&mut matcher, KEYS.v, false);
    assert_eq!(said.take(), [], "the other still holds");
    said.key(&mut matcher, KEYS.m, false);
    assert_eq!(said.take(), [(Action::PushToTalk, false)]);
}

#[test]
fn push_to_talk_and_push_to_mute_hold_apart() {
    let _serial = serial();
    let mut matcher = Matcher::new(&[
        watched("talk", Action::PushToTalk, &[KEYS.v]),
        watched("mute", Action::PushToMute, &[KEYS.m]),
    ]);
    let mut said = Said::default();
    said.key(&mut matcher, KEYS.v, true);
    said.key(&mut matcher, KEYS.m, true);
    said.key(&mut matcher, KEYS.v, false);
    assert_eq!(
        said.take(),
        [
            (Action::PushToTalk, true),
            (Action::PushToMute, true),
            (Action::PushToTalk, false)
        ]
    );
    assert!(matcher.holding(Action::PushToMute));
}

#[test]
fn losing_the_keys_lets_everything_go_once() {
    let _serial = serial();
    let mut matcher = Matcher::new(&[
        watched("talk", Action::PushToTalk, &[KEYS.v]),
        watched("mute", Action::ToggleMute, &[KEYS.m]),
    ]);
    let mut said = Said::default();
    said.key(&mut matcher, KEYS.v, true);
    said.key(&mut matcher, KEYS.m, true);
    said.take();
    matcher.release_all(&mut |action, down| said.0.push((action, down)));
    assert_eq!(said.take(), [(Action::PushToTalk, false)]);
    matcher.release_all(&mut |action, down| said.0.push((action, down)));
    assert_eq!(said.take(), [], "nothing is held to let go of");
    said.key(&mut matcher, KEYS.v, true);
    assert_eq!(said.take(), [(Action::PushToTalk, true)], "works after");
}

#[test]
fn a_modifier_alone_is_the_side_recorded() {
    let _serial = serial();
    let [left, right] = KEYS.ctrl;
    let mut matcher = Matcher::new(&[watched("talk", Action::PushToTalk, &[right])]);
    let mut said = Said::default();
    said.key(&mut matcher, left, true);
    assert_eq!(said.take(), [], "the other side");
    said.key(&mut matcher, right, true);
    assert_eq!(said.take(), [(Action::PushToTalk, true)]);
}

#[test]
fn a_portal_that_matched_the_keys_itself_says_when_it_went_down_and_up() {
    let _serial = serial();
    let mut matcher = Matcher::new(&[
        watched("talk", Action::PushToTalk, &[KEYS.v]),
        watched("deafen", Action::ToggleDeafen, &[KEYS.d]),
    ]);
    let mut said = Said::default();
    let mut set = |matcher: &mut Matcher, binding, down| {
        matcher.set(binding, down, &mut |action, down| {
            said.0.push((action, down));
        });
    };
    set(&mut matcher, 0, true);
    set(&mut matcher, 0, true);
    set(&mut matcher, 1, true);
    set(&mut matcher, 1, false);
    set(&mut matcher, 0, false);
    set(&mut matcher, 0, false);
    set(&mut matcher, 9, true);
    assert_eq!(
        said.take(),
        [
            (Action::PushToTalk, true),
            (Action::ToggleDeafen, true),
            (Action::PushToTalk, false)
        ]
    );
}

#[test]
fn keys_going_down_while_keybinds_rest_do_nothing_but_held_ones_still_let_go() {
    let _serial = serial();
    let mut matcher = Matcher::new(&[
        watched("talk", Action::PushToTalk, &[KEYS.v]),
        watched("mute", Action::ToggleMute, &[KEYS.m]),
    ]);
    let mut said = Said::default();
    said.key(&mut matcher, KEYS.v, true);
    super::super::pause(true);
    said.key(&mut matcher, KEYS.m, true);
    said.key(&mut matcher, KEYS.m, false);
    said.key(&mut matcher, KEYS.v, false);
    super::super::pause(false);
    assert_eq!(
        said.take(),
        [(Action::PushToTalk, true), (Action::PushToTalk, false)]
    );
}

#[test]
fn a_key_up_that_never_came_is_let_go_when_the_source_says_the_key_is_up() {
    let _serial = serial();
    let [left, right] = KEYS.ctrl;
    let mut matcher = Matcher::new(&[
        watched("talk", Action::PushToTalk, &[right]),
        watched("mute", Action::ToggleMute, &[KEYS.m]),
    ]);
    let mut said = Said::default();
    said.key(&mut matcher, right, true);
    said.key(&mut matcher, KEYS.m, true);
    said.take();
    // The source says Ctrl is up, and M is a key it knows nothing of.
    matcher.resync(
        Some(KEYS.m),
        |code| code != left && code != right,
        &mut |action, down| said.0.push((action, down)),
    );
    assert_eq!(said.take(), [(Action::PushToTalk, false)]);
}

#[test]
fn the_sources_listen_to_the_keyboard_and_the_mouse_as_the_keybinds_need() {
    let _serial = serial();
    let keys = Matcher::new(&[watched("talk", Action::PushToTalk, &[KEYS.v])]);
    assert!(keys.uses_keys() && !keys.uses_buttons());
    let mouse = Matcher::new(&[watched("talk", Action::PushToTalk, &[MOUSE_4])]);
    assert!(!mouse.uses_keys() && mouse.uses_buttons());
    let both = Matcher::new(&[watched("talk", Action::PushToTalk, &[KEYS.v, MOUSE_4])]);
    assert!(both.uses_keys() && both.uses_buttons());
}

#[test]
fn a_mouse_button_holds_as_a_key_does() {
    let _serial = serial();
    let mut matcher = Matcher::new(&[watched("talk", Action::PushToTalk, &[MOUSE_4])]);
    let mut said = Said::default();
    said.key(&mut matcher, MOUSE_4, true);
    said.key(&mut matcher, MOUSE_4, false);
    assert_eq!(
        said.take(),
        [(Action::PushToTalk, true), (Action::PushToTalk, false)]
    );
}
