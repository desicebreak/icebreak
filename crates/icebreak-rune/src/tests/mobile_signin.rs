//! The sign-in screen on a phone-sized window: one column across the
//! window, the token first, and buttons a finger can press.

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
        runtime.frame(1.0 / 60.0);
    }
    let [_, _, card_width, _] = rect(&runtime, "signin/card");
    assert!(card_width <= 390.0, "the column fits the window");

    let token = rect(&runtime, "signin/token");
    let link = rect(&runtime, "signin/link");
    let code = rect(&runtime, "signin/code");
    let preview = rect(&runtime, "signin/preview");
    // Stacked, in this order: the token leads, as a phone can't scan its own
    // screen.
    assert!(token[1] < link[1] && link[1] < code[1] && code[1] < preview[1]);
    for (name, found) in [
        ("token", token),
        ("link", link),
        ("code", code),
        ("preview", preview),
    ] {
        assert!(found[3] >= 44.0, "{name} is {} points tall", found[3]);
        assert!(found[0] + found[2] <= 390.0, "{name} fits across");
    }
}
