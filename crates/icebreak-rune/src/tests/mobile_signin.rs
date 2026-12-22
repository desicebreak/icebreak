//! The sign-in screen on a phone-sized window: one column across the
//! window, the form first, then the token, and buttons a finger can press.

use rune::Runtime;

use super::signed_out;
use crate::window::Window;

fn rect(runtime: &Runtime<Window>, key: &str) -> [f32; 4] {
    runtime
        .elements()
        .iter()
        .find(|e| e.key.as_deref() == Some(key))
        .map(|e| e.rect)
        .unwrap_or_else(|| panic!("no element {key}"))
}

#[test]
fn sign_in_is_one_column_with_finger_sized_buttons() {
    let mut runtime = signed_out();
    runtime.set_viewport((390.0, 844.0), 1.0);
    for _ in 0..4 {
        runtime.frame(1.0 / 60.0);
    }
    // Discord's way in, where Matrix's is offered first.
    if runtime.find("signin/network/discord").is_some() {
        super::press(&mut runtime, "signin/network/discord");
        // What was below the shorter form moves down.
        for _ in 0..30 {
            runtime.frame(1.0 / 60.0);
        }
    }
    let [_, _, card_width, _] = rect(&runtime, "signin/card");
    assert!(card_width <= 390.0, "the column fits the window");

    // The form leads, then the token: a phone can't scan its own screen.
    let keys = [
        "account", "password", "login", "forgot", "token", "link", "code", "preview",
    ];
    let found = keys.map(|key| rect(&runtime, &format!("signin/{key}")));
    for (name, [x, y, width, height]) in keys.iter().zip(found) {
        assert!(height >= 44.0, "{name} is {height} points tall");
        assert!(x + width <= 390.0, "{name} at {y} fits across");
    }
    for (at, pair) in found.windows(2).enumerate() {
        assert!(pair[0][1] < pair[1][1], "{} is out of order", keys[at + 1]);
    }
}
