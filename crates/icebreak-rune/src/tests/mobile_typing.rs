//! Writing on a phone (390×844): the composer's row, Return and Send, Back
//! after typing, and the sign-in fields above the on-screen keyboard.

use std::sync::Arc;

use icebreak_model::network::Network;
use rune::{BackGestureEvent, Ime, Key, KeyEvent, Mods, Runtime};

use super::{menu, mobile_nav::phone, press, settled, signed_out};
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

/// The open room on Discord and signed in, which offers files, GIFs and
/// stickers. Nothing is sent from it.
pub(super) fn on_discord(runtime: &mut Runtime<Window>) {
    let state = &mut runtime.state.client.app.state;
    state.preview = false;
    state.primary_mut().signed_in = Some("1".into());
    state.discord_mut().user = Some("1".into());
    state.discord_mut().linked = true;
    state.discord_mut().online = true;
    // A room's id says its network.
    let open = state.selected.clone().expect("a room is open");
    let id = format!("discord:{open}");
    for room in &mut state.rooms {
        if room.id == open {
            let room = Arc::make_mut(room);
            room.id = id.clone();
            room.network = Network::Discord;
            room.capabilities = room.network.capabilities();
            room.can_attach = true;
        }
    }
    state.selected = Some(id);
    frames(runtime);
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
    let mut runtime = writing();
    on_discord(&mut runtime);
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
    on_discord(&mut runtime);
    press(&mut runtime, "composer/tools-toggle");
    frames(&mut runtime);
    for key in ["composer/gif", "composer/sticker"] {
        let [_, y, _, height] = at(&runtime, key);
        assert!(height >= 44.0, "{key} is {height} tall");
        assert!(y >= 0.0 && y + height <= 844.0, "{key} at {y}");
    }
}

#[test]
fn return_adds_a_line_and_the_send_button_sends() {
    let mut runtime = writing();
    put(&mut runtime, "one");
    on_screen_return(&mut runtime);
    put(&mut runtime, "two");
    assert_eq!(runtime.state.composer.text, "one\ntwo");
    let [x, _, width, height] = at(&runtime, "composer/send");
    assert!(width >= 44.0 && height >= 44.0 && x + width <= 390.0);
    press(&mut runtime, "composer/send");
    frames(&mut runtime);
    assert_eq!(last_body(&runtime), "one\ntwo");
    assert_eq!(runtime.state.composer.text, "");
    assert!(rect(&runtime, "composer/send").is_none());
    // The field kept the focus, and with it the keyboard.
    put(&mut runtime, "three");
    assert_eq!(runtime.state.composer.text, "three");
}

#[test]
fn a_hardware_enter_sends_and_with_shift_adds_a_line() {
    let mut runtime = writing();
    put(&mut runtime, "one");
    enter(&mut runtime, true);
    put(&mut runtime, "two");
    assert_eq!(runtime.state.composer.text, "one\ntwo");
    enter(&mut runtime, false);
    assert_eq!(last_body(&runtime), "one\ntwo");
    assert_eq!(runtime.state.composer.text, "");
}

#[test]
fn a_draft_of_many_lines_stays_inside_the_composer() {
    let mut runtime = writing();
    put(&mut runtime, "1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12");
    let [_, row_y, _, row_height] = at(&runtime, "composer/input-row");
    let [_, y, _, height] = at(&runtime, "composer");
    assert!(height > 44.0, "the field grew: {height}");
    assert!(height <= 144.5, "and stops: {height}");
    assert!(y >= row_y && y + height <= row_y + row_height);
    assert!(row_y + row_height <= 844.0);
}

#[test]
fn back_leaves_the_channel_in_one_press_after_typing() {
    let mut runtime = writing();
    put(&mut runtime, "kept");
    // The window takes this press itself: Escape would only blur the field.
    assert!(runtime.back_gesture(BackGestureEvent::Committed));
    frames(&mut runtime);
    assert_eq!(runtime.state.mobile.pane, Pane::Home);
    assert_eq!(runtime.state.client.state().draft(), "kept");
}

#[test]
fn an_edited_message_has_buttons_to_save_it() {
    let mut runtime = writing();
    let own = runtime
        .state
        .client
        .state()
        .messages
        .iter()
        .rev()
        .find(|m| m.own)
        .expect("a message of this account")
        .item
        .clone();
    menu(&mut runtime, &own);
    // The phone's menu is a sheet of the message's actions.
    press(&mut runtime, "action/edit");
    frames(&mut runtime);
    for key in ["edit/cancel", "edit/save"] {
        let [.., height] = at(&runtime, key);
        assert!(height >= 44.0, "{key} is {height} tall");
    }
    runtime.state.editor.replace_text("corrected".to_owned());
    press(&mut runtime, "edit/save");
    let state = runtime.state.client.state();
    assert_eq!(state.message(&own).unwrap().body, "corrected");
}

/// The sign-in screen on a phone, on `network`'s form.
fn signing_in(network: Network) -> Runtime<Window> {
    let mut runtime = signed_out();
    runtime.set_viewport((390.0, 844.0), 1.0);
    frames(&mut runtime);
    let chip = format!("signin/network/{}", network.info().id);
    if runtime.find(&chip).is_some() {
        press(&mut runtime, &chip);
        settled(&mut runtime, "signin/card");
    }
    runtime
}

fn typed(runtime: &Runtime<Window>, network: Network, key: &str) -> String {
    let fields = &runtime.state.areas.servers.sign_in;
    fields.text(network, key).to_owned()
}

#[test]
fn a_sign_in_keyboard_goes_to_the_next_field() {
    // Nothing is sent: Discord's form is never submitted from here.
    let network = Network::Discord;
    let mut runtime = signing_in(network);
    press(&mut runtime, "signin/account");
    put(&mut runtime, "ana@example.org");
    enter(&mut runtime, false);
    put(&mut runtime, "secret");
    assert_eq!(typed(&runtime, network, "account"), "ana@example.org");
    assert_eq!(typed(&runtime, network, "password"), "secret");
}

#[test]
fn a_focused_sign_in_field_is_above_the_keyboard_and_below_the_bar() {
    let mut runtime = signing_in(Network::Discord);
    runtime.set_safe_area([47.0, 0.0, 34.0, 0.0]);
    frames(&mut runtime);
    // Down to the token field, to the very edge of the window.
    for _ in 0..40 {
        let [_, y, _, height] = at(&runtime, "signin/token");
        if y + height <= 810.0 {
            break;
        }
        runtime.wheel(195.0, 400.0, -20.0);
        frames(&mut runtime);
    }
    press(&mut runtime, "signin/token");
    runtime.set_keyboard_inset(336.0);
    for _ in 0..60 {
        runtime.frame(1.0 / 60.0);
    }
    let [_, y, _, height] = at(&runtime, "signin/token");
    assert!(y >= 47.0, "under the status bar: {y}");
    assert!(
        y + height <= 844.0 - 336.0,
        "under the keyboard: {y} + {height}"
    );
    let [_, top, ..] = at(&runtime, "signin/scroll");
    assert!(
        top >= 47.0,
        "the screen scrolls under the status bar: {top}"
    );
}
