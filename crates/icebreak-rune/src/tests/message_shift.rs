//! Shift held over a message: its toolbar has all its menu has.

use std::{collections::BTreeSet, sync::Arc};

use icebreak_rune_timeline::message_menu::WindowMessageMenu;
use rune::{Key, KeyEvent, Mods, PhysicalInput, Runtime};

use super::{preview_on_discord, settled};
use crate::{desktop::WindowDesktop, window::Window};

const ALL: &str = "message/toolbar/all";

fn run(runtime: &mut Runtime<Window>) {
    for _ in 0..20 {
        runtime.frame(1.0 / 60.0);
    }
}

fn shift(runtime: &mut Runtime<Window>, held: bool) {
    runtime.physical_input(PhysicalInput::Modifiers(Mods {
        shift: held,
        ..Mods::default()
    }));
    runtime.frame(1.0 / 60.0);
}

/// The newest message, one's own, which may be edited, pinned and deleted.
fn own() -> (Runtime<Window>, String) {
    let mut runtime = preview_on_discord();
    let state = &mut runtime.state.client.app.state;
    state.discord_mut().online = true;
    let messages = Arc::make_mut(&mut state.messages);
    let message = Arc::make_mut(messages.last_mut().expect("a message"));
    message.own = true;
    message.can_edit = true;
    message.can_delete = true;
    message.can_pin = true;
    message.can_forward = true;
    message.can_reply = true;
    message.can_react = true;
    let item = message.item.clone();
    runtime.update(|w, tx| w.on_focus(true, tx));
    runtime.invalidate();
    run(&mut runtime);
    (runtime, item)
}

fn point(runtime: &mut Runtime<Window>, item: &str) {
    let (x, y) = settled(runtime, item);
    runtime.pointer_move(x - 2.0, y);
    runtime.pointer_move(x, y);
    run(runtime);
}

fn rect(runtime: &Runtime<Window>, key: &str) -> Option<[f32; 4]> {
    runtime
        .elements()
        .iter()
        .find(|element| element.key.as_deref() == Some(key) && !element.exiting)
        .map(|element| element.rect)
}

/// What follows `prefix` in the keys on screen that are one level under it.
fn keys(runtime: &Runtime<Window>, prefix: &str) -> BTreeSet<String> {
    let skipped = ["all", "quick", "backdrop", "scroll"];
    runtime
        .elements()
        .iter()
        .filter(|element| !element.exiting)
        .filter_map(|element| element.key.as_deref()?.strip_prefix(prefix))
        .filter(|key| !key.contains('/') && !skipped.contains(key))
        .map(str::to_owned)
        .collect()
}

#[test]
fn shift_shows_all_the_menu_has_and_moves_nothing_that_was_there() {
    let (mut runtime, item) = own();
    point(&mut runtime, &item);
    let bar = rect(&runtime, "message/toolbar").expect("its toolbar");
    assert!(rect(&runtime, ALL).is_none());

    shift(&mut runtime, true);
    let all = rect(&runtime, ALL).expect("at once, the pointer still");
    assert_eq!(rect(&runtime, "message/toolbar"), Some(bar));
    assert!(all[0] + all[2] <= bar[0] + 1.0, "{all:?} beside {bar:?}");
    let shown = keys(&runtime, "message/toolbar/");
    assert!(
        shown.contains("delete") && shown.contains("pin"),
        "{shown:?}"
    );

    let left = |name: &str| rect(&runtime, &format!("message/toolbar/{name}")).expect(name)[0];
    assert!(
        shown
            .iter()
            .all(|name| left(name) <= left("delete") || left(name) > bar[0])
    );

    shift(&mut runtime, false);
    assert!(rect(&runtime, ALL).is_none(), "gone as Shift is let go");
    runtime.state.open_message_menu(&item, (300.0, 0.0));
    runtime.invalidate();
    run(&mut runtime);
    assert_eq!(shown, keys(&runtime, "message-menu/"));
}

#[test]
fn it_shows_on_arriving_with_shift_held_and_goes_with_the_focus() {
    let (mut runtime, item) = own();
    shift(&mut runtime, true);
    assert!(
        rect(&runtime, ALL).is_none(),
        "the pointer is on no message"
    );
    point(&mut runtime, &item);
    assert!(rect(&runtime, ALL).is_some());
    runtime.update(|w, tx| w.on_focus(false, tx));
    run(&mut runtime);
    assert!(rect(&runtime, ALL).is_none());
}

#[test]
fn capitals_typed_with_the_pointer_left_on_a_message_show_nothing() {
    let (mut runtime, item) = own();
    super::press(&mut runtime, "composer");
    point(&mut runtime, &item);
    let key = |runtime: &mut Runtime<Window>, text: &str, mods: Mods| {
        runtime.key(KeyEvent {
            key: Key::Text(text.into()),
            mods,
        });
        runtime.frame(1.0 / 60.0);
    };
    key(&mut runtime, "h", Mods::default());
    shift(&mut runtime, true);
    assert!(rect(&runtime, ALL).is_none());
    let held = Mods {
        shift: true,
        ..Mods::default()
    };
    key(&mut runtime, "I", held);
    assert_eq!(runtime.state.composer.text, "hI", "the keys go on");
    assert!(rect(&runtime, ALL).is_none());
    point(&mut runtime, &item);
    assert!(rect(&runtime, ALL).is_some(), "the pointer moved again");
}

#[test]
fn delete_from_it_asks_nothing_and_a_reminder_opens_its_times() {
    let (mut runtime, item) = own();
    point(&mut runtime, &item);
    shift(&mut runtime, true);
    let (x, y) = settled(&mut runtime, "message/toolbar/remind");
    click(&mut runtime, x, y);
    settled(&mut runtime, "message-menu/remind/1h");
    assert!(runtime.find("message-menu/delete").is_none());
    super::press(&mut runtime, "message-menu/remind");
    assert!(
        runtime.find("message-menu").is_none(),
        "folding it closes it"
    );

    point(&mut runtime, &item);
    let (x, y) = settled(&mut runtime, "message/toolbar/delete");
    click(&mut runtime, x, y);
    let state = runtime.state.client.state();
    assert!(state.confirm_delete.is_none());
    assert!(state.message(&item).is_none_or(|message| message.deleted));
}

/// A click that leaves the modifier keys as they are.
fn click(runtime: &mut Runtime<Window>, x: f32, y: f32) {
    runtime.pointer_move(x, y);
    runtime.pointer_down(x, y);
    runtime.pointer_up(x, y);
    run(runtime);
}

#[test]
fn a_narrow_column_puts_them_under_the_bar() {
    let (mut runtime, item) = own();
    // One line in a group, with another after it that the bar reaches over.
    let messages = Arc::make_mut(&mut runtime.state.client.app.state.messages);
    let mut line = (*messages.pop().expect("a message")).clone();
    line.body = "words".into();
    line.reply = None;
    line.reactions.clear();
    for name in ["before", &item, "next"] {
        line.item = name.into();
        line.id = name.into();
        messages.push(Arc::new(line.clone()));
    }
    runtime.state.areas.messages.selected = Some("words".into());
    runtime.set_viewport((820.0, 640.0), 1.0);
    runtime.invalidate();
    run(&mut runtime);
    point(&mut runtime, &item);
    shift(&mut runtime, true);
    let bar = rect(&runtime, "message/toolbar").expect("its toolbar");
    let all = rect(&runtime, ALL).expect("the rest");
    assert!(all[1] >= bar[1] + bar[3] - 1.0, "{all:?} under {bar:?}");
    let row = rect(&runtime, &item).expect("its row");
    assert!(all[0] >= row[0], "{all:?} in {row:?}");
    let next = rect(&runtime, "next").expect("the next message");
    let (x, y) = settled(&mut runtime, "message/toolbar/remind");
    assert!(y > next[1], "{y} is over {next:?}");
    click(&mut runtime, x, y);
    settled(&mut runtime, "message-menu/remind/1h");
    let menu = runtime.state.areas.messages.menu.as_ref();
    assert_eq!(menu.map(|menu| menu.item.as_str()), Some(item.as_str()));
}
