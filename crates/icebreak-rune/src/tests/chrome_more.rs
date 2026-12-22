//! The chrome around the timeline: system notices, a server tag's card,
//! the empty pins tip and the search heading.

use std::{num::NonZeroU64, sync::Arc};

use icebreak_app_state::{Pins, Search};
use icebreak_model::chat::{ChatMessage, Notice, NoticeKind, ServerTag};
use rune::{Key, KeyEvent, Mods, Runtime};

use super::{press, preview};
use crate::window::Window;
use icebreak_rune_timeline::chrome::search;

fn settle(runtime: &mut Runtime<Window>) {
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
}

fn escape(runtime: &mut Runtime<Window>) {
    runtime.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    runtime.frame(1.0 / 60.0);
}

/// Changes the first message, and returns its item.
fn first_message(runtime: &mut Runtime<Window>, edit: impl FnOnce(&mut ChatMessage)) -> String {
    let state = &mut runtime.state.client.app.state;
    let messages = Arc::make_mut(&mut state.messages);
    let first = Arc::make_mut(messages.first_mut().expect("a message"));
    edit(first);
    let item = first.item.clone();
    settle(runtime);
    item
}

#[test]
fn a_system_notice_replaces_the_author_and_body() {
    let mut runtime = preview();
    let item = first_message(&mut runtime, |message| {
        message.notice = Some(Notice {
            kind: NoticeKind::RecipientAdd {
                target: Some(("discord:5".into(), "Robin".into())),
                group: true,
            },
            text: String::new(),
        });
    });
    super::settled(&mut runtime, &item);
    let elements = runtime.elements();
    assert!(
        elements.iter().any(|e| e
            .text
            .as_deref()
            .is_some_and(|text| text.contains("added Robin to the group."))),
        "the notice reads as a sentence"
    );
    assert!(
        runtime.find(&format!("author/{item}")).is_none(),
        "no author line"
    );
}

#[test]
fn a_server_tag_opens_its_card_and_escape_closes_it() {
    let mut runtime = preview();
    let item = first_message(&mut runtime, |message| {
        message.tag = Some(ServerTag {
            text: "CATS".into(),
            badge: None,
            guild: NonZeroU64::new(77),
        });
    });
    press(&mut runtime, &format!("tag/{item}"));
    assert!(runtime.find("tag-card").is_some());
    escape(&mut runtime);
    assert!(runtime.find("tag-card").is_none());
}

#[test]
fn an_empty_pins_list_tells_who_can_pin() {
    let mut runtime = preview();
    let room = runtime.state.client.state().selected.clone().unwrap();
    runtime.state.client.app.state.pins = Some(Pins {
        room,
        messages: Some(Ok(Vec::new())),
    });
    settle(&mut runtime);
    assert!(runtime.find("pins/tip").is_some());
}

#[test]
fn the_search_heading_counts_the_results() {
    let mut found = Search::default();
    assert_eq!(search::count(&found), "No Results");
    found.loading = true;
    assert_eq!(search::count(&found), "Searching…");
    found.loading = false;
    found.total = 1;
    assert_eq!(search::count(&found), "1 Result");
    found.total = 12;
    assert_eq!(search::count(&found), "12 Results");
}

#[test]
fn the_delete_question_carries_the_shift_protip() {
    let mut runtime = preview();
    super::menu(&mut runtime, "general-3");
    press(&mut runtime, "message-menu/delete");
    assert!(runtime.find("delete/prompt").is_some());
    assert!(runtime.find("delete/tip").is_some());
    press(&mut runtime, "delete/cancel");
    assert!(runtime.find("delete/prompt").is_none());
}
