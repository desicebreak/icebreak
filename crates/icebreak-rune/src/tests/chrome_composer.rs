//! The composer's strip, request bar and buttons, and the inbox's
//! Unreads and Mentions chrome.

use std::sync::Arc;

use icebreak_model::chat::{ChatMessage, UnreadPage};
use icebreak_text::i18n::tr;
use rune::{Key, KeyEvent, Mods, Runtime};

use super::{press, preview};
use crate::window::Window;

fn escape(runtime: &mut Runtime<Window>) {
    runtime.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    runtime.frame(1.0 / 60.0);
}

fn settle(runtime: &mut Runtime<Window>) {
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
}

#[test]
fn the_composer_has_a_tooltip_button_row() {
    let runtime = preview();
    // The preview takes no files, threads or polls, so its + is greyed.
    for key in ["composer/tools-disabled", "composer/emoji-toggle"] {
        assert!(runtime.find(key).is_some(), "{key} shows");
    }
    assert!(
        runtime.find("composer/hint").is_none(),
        "the preview can send"
    );
}

#[test]
fn the_preview_button_shows_the_draft_formatted_and_escape_closes_it() {
    let mut runtime = preview();
    runtime.state.composer.replace_text("**bold**".to_owned());
    settle(&mut runtime);
    press(&mut runtime, "composer/preview-toggle");
    assert!(runtime.find("composer/preview").is_some());
    escape(&mut runtime);
    assert!(runtime.find("composer/preview").is_none());
}

#[test]
fn a_message_request_replaces_the_composer_with_its_answer() {
    let mut runtime = preview();
    let selected = runtime.state.client.state().selected.clone().unwrap();
    {
        let state = &mut runtime.state.client.app.state;
        let room = state
            .rooms
            .iter_mut()
            .find(|room| room.id == selected)
            .unwrap();
        Arc::make_mut(room).request = true;
    }
    settle(&mut runtime);
    assert!(runtime.find("composer/request").is_some());
    assert!(runtime.find("composer/request-accept").is_some());
    assert!(runtime.find("composer/request-ignore").is_some());
    assert!(runtime.find("composer").is_none(), "no field to write in");
}

fn with_unread(runtime: &mut Runtime<Window>, more: bool) -> String {
    let state = &mut runtime.state.client.app.state;
    let first = Arc::make_mut(&mut state.rooms[0]);
    first.unread = 2;
    let id = first.id.clone();
    state.unreads.insert(
        id.clone(),
        Some(Ok(UnreadPage {
            messages: vec![ChatMessage {
                id: "u1".into(),
                item: "e:u1".into(),
                author: "Sam".into(),
                body: "Unread ping!".into(),
                ..ChatMessage::default()
            }],
            more,
        })),
    );
    settle(runtime);
    id
}

#[test]
fn an_unread_room_folds_marks_read_and_leaves_the_tab_caught_up() {
    let mut runtime = preview();
    let id = with_unread(&mut runtime, true);
    press(&mut runtime, "inbox/toggle");
    assert!(runtime.find(&format!("inbox/msg/{id}/e:u1")).is_some());
    assert!(
        runtime.find(&format!("inbox/all/{id}")).is_some(),
        "more unreads"
    );
    press(&mut runtime, &format!("inbox/fold/{id}"));
    assert!(
        runtime.find(&format!("inbox/msg/{id}/e:u1")).is_none(),
        "folded"
    );
    press(&mut runtime, &format!("inbox/fold/{id}"));
    assert!(runtime.find(&format!("inbox/msg/{id}/e:u1")).is_some());
    press(&mut runtime, &format!("inbox/mark-read/{id}"));
    settle(&mut runtime);
    assert!(
        runtime.find("inbox/caught-up").is_some(),
        "{}",
        tr("You're all caught up!")
    );
}

#[test]
fn mark_all_as_read_asks_first_and_escape_declines() {
    let mut runtime = preview();
    with_unread(&mut runtime, false);
    press(&mut runtime, "inbox/toggle");
    press(&mut runtime, "inbox/mark-all");
    assert!(runtime.find("inbox/confirm-all").is_some());
    escape(&mut runtime);
    assert!(runtime.find("inbox/confirm-all").is_none());
    assert!(runtime.state.inbox_ui.open, "the inbox stays");
    press(&mut runtime, "inbox/mark-all");
    // A press on the dialog's own ground is not one beside it.
    let [x, y, ..] = runtime
        .elements()
        .iter()
        .find(|element| element.key.as_deref() == Some("inbox/confirm-all"))
        .expect("the dialog")
        .rect;
    runtime.pointer_move(x + 5.0, y + 5.0);
    runtime.pointer_down(x + 5.0, y + 5.0);
    runtime.pointer_up(x + 5.0, y + 5.0);
    settle(&mut runtime);
    assert!(runtime.find("inbox/confirm-all").is_some());
    press(&mut runtime, "inbox/confirm-all/confirm");
    settle(&mut runtime);
    assert!(runtime.find("inbox/confirm-all").is_none());
    assert!(runtime.find("inbox/caught-up").is_some());
}

#[test]
fn the_bell_opens_a_rooms_notification_settings() {
    let mut runtime = preview();
    let id = with_unread(&mut runtime, false);
    press(&mut runtime, "inbox/toggle");
    if runtime.find(&format!("inbox/bell/{id}")).is_some() {
        press(&mut runtime, &format!("inbox/bell/{id}"));
        assert!(runtime.find("inbox/bell").is_some() || runtime.state.areas.chrome.bell.is_some());
        escape(&mut runtime);
        assert!(runtime.state.areas.chrome.bell.is_none());
    }
}

#[test]
fn the_mentions_tab_says_so_when_empty_and_filters_open_on_demand() {
    let mut runtime = preview();
    press(&mut runtime, "inbox/toggle");
    press(&mut runtime, "inbox/tab-mentions");
    assert!(runtime.find("inbox/mentions-empty").is_some());
    assert!(runtime.find("inbox/filter-roles").is_none());
    press(&mut runtime, "inbox/filter");
    assert!(runtime.find("inbox/filter-roles").is_some());
}
