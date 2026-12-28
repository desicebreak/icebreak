//! What the desktop shows as a card beside a button is a sheet across the
//! foot of a phone's window, which a press over it closes.

use icebreak_rune_timeline::message_menu::WindowMessageMenu;
use rune::Runtime;

use super::{mobile_nav::phone, press};
use crate::window::Window;

fn frames(runtime: &mut Runtime<Window>) {
    runtime.invalidate();
    for _ in 0..20 {
        runtime.frame(1.0 / 60.0);
    }
}

/// `sheet` is as wide as the phone and ends at its foot; a press on the
/// rest of the window closes it.
fn is_a_sheet(runtime: &mut Runtime<Window>, sheet: &str) {
    frames(runtime);
    super::at_rest(runtime);
    let card = format!("{sheet}/card");
    let [x, y, w, h] = runtime
        .elements()
        .iter()
        .find(|e| e.key.as_deref() == Some(card.as_str()))
        .map(|e| e.rect)
        .unwrap_or_else(|| panic!("no element {card}"));
    assert!(x.abs() < 1.0 && (w - 390.0).abs() < 1.0, "{sheet}: {x} {w}");
    assert!((y + h - 844.0).abs() < 1.0, "{sheet} ends at {}", y + h);
    assert!(y > 44.0, "{sheet} leaves room to press beside it: {y}");
    runtime.pointer_move(195.0, y / 2.0);
    runtime.pointer_down(195.0, y / 2.0);
    runtime.pointer_up(195.0, y / 2.0);
    frames(runtime);
    assert!(runtime.find(&card).is_none(), "{sheet} closed");
}

#[test]
fn the_accounts_card_is_a_sheet() {
    let mut runtime = phone();
    press(&mut runtime, "sidebar/account");
    is_a_sheet(&mut runtime, "account/popover-sheet");
}

#[test]
fn a_messages_menu_and_the_composers_are_sheets() {
    let mut runtime = phone();
    press(&mut runtime, "row");
    frames(&mut runtime);
    let messages = &runtime.state.client.state().messages;
    let item = messages.last().expect("a message").item.clone();
    runtime.state.open_message_menu(&item, (195.0, 400.0));
    is_a_sheet(&mut runtime, "message-menu/sheet");
    runtime.state.composer_tools.tools_open = true;
    is_a_sheet(&mut runtime, "composer/tools-sheet");
}
