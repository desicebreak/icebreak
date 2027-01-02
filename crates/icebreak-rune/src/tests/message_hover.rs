//! What a message shows while the pointer is on it, its author's colours,
//! and how its menu is grouped.

use std::sync::Arc;

use icebreak_model::chat::{ChatMessage, NameStyle};
use icebreak_rune_timeline::message_menu::WindowMessageMenu;
use rune::{Color, Runtime};

use super::{preview_on_discord, settled};
use crate::window::Window;

/// Two messages, by Ann and by Bea, who both have a green name style.
fn two(change: impl Fn(&mut ChatMessage)) -> Runtime<Window> {
    let mut runtime = preview_on_discord();
    let state = &mut runtime.state.client.app.state;
    state.discord_mut().online = true;
    let first = state.messages[0].clone();
    let made = ["Ann", "Bea"].map(|name| {
        let mut message = (*first).clone();
        message.item = format!("m-{name}");
        message.id.clone_from(&message.item);
        message.author = name.into();
        message.sender = format!("@{name}:preview.local");
        message.style = Some(Arc::new(NameStyle::new(4, 1, &[0x00ff99])));
        change(&mut message);
        Arc::new(message)
    });
    state.messages = Arc::new(made.into());
    runtime.invalidate();
    runtime
}

fn run(runtime: &mut Runtime<Window>) {
    for _ in 0..30 {
        runtime.frame(1.0 / 60.0);
    }
}

fn ink(runtime: &Runtime<Window>, name: &str) -> Option<Color> {
    runtime
        .elements()
        .iter()
        .find(|element| element.text.as_deref() == Some(name))
        .and_then(|element| element.text_color)
}

fn colours_show_under_the_pointer(mut runtime: Runtime<Window>) {
    let (x, y) = settled(&mut runtime, "m-Ann");
    let rest = ink(&runtime, "Ann");
    assert_eq!(rest, Some(runtime.state.look.text));
    runtime.pointer_move(x, y);
    run(&mut runtime);
    let green = runtime.state.look.name(0x00ff99, runtime.state.look.chat);
    assert_eq!(ink(&runtime, "Ann"), Some(green));
    assert_eq!(ink(&runtime, "Bea"), rest, "only the one pointed at");
    let (x, y) = settled(&mut runtime, "m-Bea");
    runtime.pointer_move(x, y);
    run(&mut runtime);
    assert_eq!(ink(&runtime, "Ann"), rest);
    assert_eq!(ink(&runtime, "Bea"), Some(green));
}

#[test]
fn an_authors_colours_show_while_the_pointer_is_on_the_message() {
    colours_show_under_the_pointer(two(|_| {}));
}

#[test]
fn they_show_on_a_message_without_a_toolbar_too() {
    colours_show_under_the_pointer(two(|message| {
        message.can_reply = false;
        message.can_edit = false;
        message.can_delete = false;
        message.can_react = false;
        message.can_pin = false;
        message.can_forward = false;
    }));
}

#[test]
fn with_name_styles_off_the_pointer_changes_no_name() {
    let mut runtime = two(|_| {});
    runtime.state.prefs.put("name_styles", &false);
    runtime.invalidate();
    let (x, y) = settled(&mut runtime, "m-Ann");
    runtime.pointer_move(x, y);
    run(&mut runtime);
    assert_eq!(ink(&runtime, "Ann"), Some(runtime.state.look.text));
}

#[test]
fn the_colours_stay_while_the_messages_menu_is_open() {
    let mut runtime = two(|_| {});
    settled(&mut runtime, "m-Ann");
    runtime.state.open_message_menu("m-Ann", (300.0, 100.0));
    runtime.invalidate();
    run(&mut runtime);
    assert_ne!(ink(&runtime, "Ann"), ink(&runtime, "Bea"));
}

/// The rows of `m-Ann`'s menu from the top, a gap of over a row's height
/// between two standing for the line there.
fn groups(change: impl Fn(&mut ChatMessage)) -> Vec<Vec<String>> {
    let mut runtime = two(change);
    settled(&mut runtime, "m-Ann");
    runtime.state.open_message_menu("m-Ann", (300.0, 0.0));
    runtime.invalidate();
    run(&mut runtime);
    let mut groups: Vec<Vec<String>> = Vec::new();
    let mut end = f32::MIN;
    for element in runtime.elements() {
        let Some(key) = element.key.as_deref() else {
            continue;
        };
        let Some(row) = key.strip_prefix("message-menu/") else {
            continue;
        };
        if element.role != "menuitem" {
            continue;
        }
        let [_, y, _, h] = element.rect;
        if y > end + 4.0 {
            groups.push(Vec::new());
        }
        groups.last_mut().expect("a group").push(row.to_owned());
        end = y + h;
    }
    groups
}

#[test]
fn the_menus_rows_are_grouped_as_discords() {
    let own = groups(|message| {
        message.own = true;
        message.can_edit = true;
        message.can_delete = true;
        message.can_pin = true;
        message.can_forward = true;
        message.can_reply = true;
        message.can_react = true;
        message.reactions.clear();
    });
    let group = |first: &str| {
        own.iter()
            .find(|group| group[0] == first)
            .unwrap_or_else(|| panic!("no group starts with {first}: {own:?}"))
    };
    assert_eq!(*group("add-reaction"), ["add-reaction"]);
    assert_eq!(group("edit")[..3], ["edit", "reply", "forward"]);
    let rest = group("copy-text");
    assert_eq!(rest[1], "pin");
    assert_eq!(*group("delete"), ["delete"]);
}

#[test]
fn a_message_without_words_keeps_the_line_over_its_last_group() {
    let groups = groups(|message| {
        message.body.clear();
        message.can_edit = false;
        message.can_reply = true;
        message.can_pin = true;
    });
    assert!(groups.iter().any(|group| group[0] == "reply"), "{groups:?}");
    assert!(groups.iter().any(|group| group[0] == "pin"), "{groups:?}");
}
