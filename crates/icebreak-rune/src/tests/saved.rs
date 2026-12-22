//! For Later: the menu's Bookmark Message and Create Reminder, the inbox's
//! tab, and a due reminder's notification.

use std::sync::Arc;

use icebreak_model::chat::{ChatMessage, SavedMessage};
use rune::Runtime;

use super::{desktop::with_fake, press, preview_on_discord, settled};
use crate::window::Window;
use icebreak_rune_timeline::message_menu::WindowMessageMenu;

/// The open room and its newest message.
fn newest(runtime: &Runtime<Window>) -> (String, ChatMessage) {
    let state = runtime.state.client.state();
    (
        state.selected.clone().expect("an open room"),
        state.messages.last().expect("a message").as_ref().clone(),
    )
}

fn entry(room: &str, item: &str, due_ms: Option<u64>) -> SavedMessage {
    SavedMessage {
        room: room.into(),
        item: item.into(),
        saved_ms: 1,
        due_ms,
        message: None,
    }
}

fn saved(runtime: &mut Runtime<Window>, list: Vec<SavedMessage>) {
    let state = &mut runtime.state.client.app.state;
    state.saved.list = Arc::new(list);
    state.saved.loaded = true;
    runtime.invalidate();
}

fn open_menu(runtime: &mut Runtime<Window>, item: &str) {
    runtime.state.open_message_menu(item, (300.0, 100.0));
    runtime.invalidate();
}

#[test]
fn the_menu_bookmarks_and_folds_the_reminder_times_open() {
    let mut runtime = preview_on_discord();
    let (room, message) = newest(&runtime);
    open_menu(&mut runtime, &message.item);
    let (_, bookmark) = settled(&mut runtime, "message-menu/bookmark");
    let (_, remind) = settled(&mut runtime, "message-menu/remind");
    assert!(remind > bookmark, "the reminder comes under the bookmark");
    if runtime.find("message-menu/copy-text").is_some() {
        let (_, copy) = settled(&mut runtime, "message-menu/copy-text");
        assert!(bookmark > copy, "after Copy Text");
    }
    assert!(runtime.find("message-menu/remind/1h").is_none());
    press(&mut runtime, "message-menu/remind");
    for key in ["30m", "1h", "4h", "tomorrow", "week"] {
        settled(&mut runtime, &format!("message-menu/remind/{key}"));
    }
    assert!(runtime.find("message-menu/remind/remove").is_none());

    // With its reminder set, the times offer to take it off.
    saved(
        &mut runtime,
        vec![entry(&room, &message.item, Some(u64::MAX))],
    );
    settled(&mut runtime, "message-menu/remind/remove");
    press(&mut runtime, "message-menu/remind/remove");
    assert!(runtime.state.areas.messages.menu.is_none());
}

#[test]
fn a_room_that_cannot_save_offers_neither_row() {
    let mut runtime = preview_on_discord();
    let (room, message) = newest(&runtime);
    let state = &mut runtime.state.client.app.state;
    for other in &mut state.rooms {
        if other.id == room {
            Arc::make_mut(other)
                .capabilities
                .remove(icebreak_model::capability::Capability::SavedMessages);
        }
    }
    open_menu(&mut runtime, &message.item);
    settled(&mut runtime, "message-menu");
    assert!(runtime.find("message-menu/bookmark").is_none());
    assert!(runtime.find("message-menu/remind").is_none());
}

#[test]
fn for_later_lists_what_is_saved_and_says_when_nothing_is() {
    let mut runtime = preview_on_discord();
    let (room, message) = newest(&runtime);
    press(&mut runtime, "inbox/toggle");
    press(&mut runtime, "inbox/tab-for-later");
    saved(&mut runtime, vec![]);
    settled(&mut runtime, "inbox/saved-empty");

    let mut kept = entry(&room, &message.item, Some(1));
    kept.message = Some(Arc::new(message.clone()));
    let gone = entry(&room, "d:1", None);
    saved(&mut runtime, vec![kept, gone]);
    settled(&mut runtime, &format!("inbox/saved/{}", message.item));
    // A deleted message still lists, to be removed.
    settled(&mut runtime, "inbox/saved/d:1");
    press(&mut runtime, "inbox/saved/d:1/remove");
}

#[test]
fn a_due_reminder_notifies_once() {
    let (mut runtime, fake) = with_fake();
    let room = runtime.state.client.state().selected.clone().unwrap();
    runtime.state.around.focused = false;
    // One long overdue when Icebreak first lists them isn't told of.
    saved(&mut runtime, vec![entry(&room, "d:4", Some(1))]);
    for _ in 0..3 {
        runtime.frame(1.0 / 60.0);
    }
    assert!(fake.seen().notified.is_empty());

    let later = icebreak_text::clock::now_ms() + 3_600_000;
    saved(
        &mut runtime,
        vec![
            entry(&room, "d:4", Some(1)),
            entry(&room, "d:5", Some(1)),
            entry(&room, "d:6", Some(later)),
        ],
    );
    for _ in 0..3 {
        runtime.frame(1.0 / 60.0);
    }
    assert_eq!(fake.seen().notified, [(room.clone(), true)]);
    assert_eq!(runtime.state.reminders.next, Some(later));

    // A changed list is read again, without telling of the same one twice.
    saved(&mut runtime, vec![entry(&room, "d:5", Some(1))]);
    for _ in 0..3 {
        runtime.frame(1.0 / 60.0);
    }
    assert_eq!(fake.seen().notified.len(), 1);
    assert_eq!(runtime.state.reminders.next, None);
}
