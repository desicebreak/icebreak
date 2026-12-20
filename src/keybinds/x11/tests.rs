use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use icebreak_protocol::keybinds::{Action, Key, MOUSE_4, MOUSE_5, Shortcut, Watched};

use super::*;
use crate::keybinds::Toggled;

#[test]
fn an_x11_keycode_is_evdevs_plus_8() {
    // evdev's V is 47, and the X server's is 55.
    assert_eq!(key_code(55), 47);
    assert_eq!(key_code(8 + 29), 29, "Left Ctrl");
    assert_eq!(key_code(3), 0, "never below zero");
}

#[test]
fn the_side_buttons_are_mouse_4_and_5_and_no_other_button_is_a_keybind() {
    assert_eq!(button_code(8), Some(MOUSE_4), "back");
    assert_eq!(button_code(9), Some(MOUSE_5), "forward");
    for button in 1..=7 {
        assert_eq!(button_code(button), None, "left, middle, right, the wheel");
    }
    assert_eq!(button_code(10), None);
}

/// Waits up to two seconds for push to talk to be `held` or not.
fn wait_held(held: bool) {
    let until = Instant::now() + Duration::from_secs(2);
    while icebreak_audio::push_to_talk::held() != held {
        assert!(Instant::now() < until, "the key wasn't held: {held}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn watched(id: &str, action: Action, keys: &[(u32, &str)]) -> Watched {
    Watched {
        id: id.into(),
        action,
        keys: Shortcut::new(
            keys.iter()
                .map(|&(scancode, trigger)| Key {
                    scancode,
                    name: trigger.to_uppercase(),
                    trigger: Some(trigger.into()),
                })
                .collect(),
        )
        .unwrap(),
    }
}

/// Pressing the keys in another client runs the keybinds, and the side
/// buttons. Needs `DISPLAY` on a private X server, such as `Xvfb :57`, and
/// `xdotool`, which types through XTEST as a keyboard would.
#[test]
#[ignore = "needs DISPLAY on a private X server and xdotool"]
fn x11_hears_the_keys_whatever_has_the_focus() {
    let toggles = Arc::new(Mutex::new(Vec::new()));
    let heard = toggles.clone();
    let toggled: Toggled = Arc::new(move |action| heard.lock().unwrap().push(action));
    let matcher = Matcher::new(&[
        watched("talk", Action::PushToTalk, &[(47, "v")]), // evdev's V
        watched("mute", Action::ToggleMute, &[(29, "Control_L"), (50, "m")]),
        watched("mouse", Action::ToggleDeafen, &[(MOUSE_4, "")]),
    ]);
    let events = Events::start(matcher, Sink::new(toggled), Arc::new(|_| {})).unwrap();
    let xdotool = |args: &[&str]| {
        let status = std::process::Command::new("xdotool")
            .args(args)
            .status()
            .unwrap();
        assert!(status.success());
    };
    xdotool(&["keydown", "v"]);
    wait_held(true);
    xdotool(&["keyup", "v"]);
    wait_held(false);
    // Another key leaves it alone.
    xdotool(&["key", "b"]);
    std::thread::sleep(Duration::from_millis(100));
    assert!(!icebreak_audio::push_to_talk::held());
    // The right Ctrl holds the combination as well as the left.
    xdotool(&["key", "Control_R+m"]);
    xdotool(&["key", "m"]);
    // The back button, which X numbers 8; the wheel's 4 is no keybind.
    xdotool(&["click", "4"]);
    xdotool(&["click", "8"]);
    let until = Instant::now() + Duration::from_secs(2);
    while toggles.lock().unwrap().len() < 2 {
        assert!(Instant::now() < until, "the toggles weren't heard");
        std::thread::sleep(Duration::from_millis(10));
    }
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(
        *toggles.lock().unwrap(),
        [Action::ToggleMute, Action::ToggleDeafen],
        "M alone and the wheel did nothing"
    );
    drop(events);
}
