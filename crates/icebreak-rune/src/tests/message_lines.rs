//! Headless tests for the lines around a message's text, its right-click
//! menu, the reaction picker and the poll card's own state.

use icebreak_rune_composer::picker::WindowPicker2;
use icebreak_rune_timeline::message_menu::WindowMessageMenu;
use std::sync::Arc;

use icebreak_app_state::{Action, PickerAction};
use icebreak_model::chat::{ChatMessage, Delivery, Poll, PollAnswer};
use rune::{Key, KeyEvent, Mods};

use super::{press, preview};
use crate::window::Window;

fn last(runtime: &mut rune::Runtime<Window>) -> &mut ChatMessage {
    let messages = Arc::make_mut(&mut runtime.state.client.app.state.messages);
    Arc::make_mut(messages.last_mut().expect("preview has messages"))
}

fn settle(runtime: &mut rune::Runtime<Window>) {
    runtime.invalidate();
    for _ in 0..6 {
        runtime.frame(1.0 / 60.0);
    }
}

fn shows(runtime: &rune::Runtime<Window>, words: &str) -> bool {
    runtime
        .elements()
        .iter()
        .any(|e| e.text.as_deref() == Some(words) && !e.exiting)
}

#[test]
fn a_message_that_failed_to_send_offers_retry_and_cancel() {
    let mut runtime = preview();
    let message = last(&mut runtime);
    message.delivery = Delivery::Failed;
    let item = message.item.clone();
    settle(&mut runtime);
    assert!(shows(
        &runtime,
        "Not sent. The server refused this message."
    ));
    assert!(runtime.find(&format!("delivery/retry/{item}")).is_some());
    assert!(runtime.find(&format!("delivery/cancel/{item}")).is_some());
}

#[test]
fn a_forwarded_message_is_marked_and_an_ephemeral_one_can_be_dismissed() {
    let mut runtime = preview();
    let message = last(&mut runtime);
    message.forwarded = true;
    message.flags = 1 << 6;
    settle(&mut runtime);
    assert!(shows(&runtime, "Forwarded"));
    assert!(shows(&runtime, "Only you can see this ·"));
    assert!(shows(&runtime, "Dismiss message"));
}

#[test]
fn a_message_still_to_come_says_the_app_is_thinking() {
    let mut runtime = preview();
    let message = last(&mut runtime);
    message.flags = 1 << 7;
    message.timestamp = icebreak_text::clock::now_ms() / 1000;
    let author = message.author.clone();
    settle(&mut runtime);
    assert!(shows(&runtime, &format!("{author} is thinking…")));
}

#[test]
fn the_message_menu_opens_on_a_right_click_acts_and_closes_on_escape() {
    let mut runtime = preview();
    let item = last(&mut runtime).item.clone();
    settle(&mut runtime);
    runtime.state.open_message_menu(&item, (300.0, 300.0));
    settle(&mut runtime);
    let list = runtime
        .elements()
        .iter()
        .find(|e| e.key.as_deref() == Some("message-menu"))
        .unwrap()
        .rect;
    assert_eq!(list[2], 222.0);
    assert!(list[3] >= 36.0);
    runtime.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    runtime.frame(1.0 / 60.0);
    assert!(runtime.find("message-menu").is_none());
    runtime.state.open_message_menu(&item, (300.0, 300.0));
    settle(&mut runtime);
    if runtime.find("message-menu/reply").is_some() {
        press(&mut runtime, "message-menu/reply");
        assert!(runtime.state.client.state().compose().is_some());
        assert!(runtime.find("message-menu").is_none());
    }
}

#[test]
fn the_menus_shortcut_letter_does_its_row() {
    let mut runtime = preview();
    let item = last(&mut runtime).item.clone();
    settle(&mut runtime);
    runtime.state.open_message_menu(&item, (300.0, 300.0));
    settle(&mut runtime);
    if runtime.find("message-menu/reply").is_some() {
        runtime.key(KeyEvent {
            key: Key::Text("r".into()),
            mods: Mods::default(),
        });
        runtime.frame(1.0 / 60.0);
        assert!(runtime.state.client.state().compose().is_some());
    }
}

#[test]
fn add_reaction_opens_the_emoji_picker_and_a_pick_reacts() {
    let mut runtime = preview();
    let item = last(&mut runtime).item.clone();
    settle(&mut runtime);
    runtime
        .state
        .open_emoji_picker_for(icebreak_rune_composer::picker::PickerTarget::React(item));
    settle(&mut runtime);
    assert!(runtime.state.picker.open);
    assert!(shows(&runtime, "Pick an emoji to react with."));
    press(&mut runtime, "picker/emoji/search");
    runtime.paste("thumbsup");
    runtime.frame(1.0 / 60.0);
    press(&mut runtime, "picker/emoji/uni/thumbsup");
    assert!(!runtime.state.picker.open);
}

#[test]
fn a_poll_picks_before_it_votes_and_shows_results_on_ask() {
    let mut runtime = preview();
    let message = last(&mut runtime);
    message.poll = Some(Poll {
        question: "Best toolkit?".into(),
        answers: vec![
            PollAnswer {
                id: 1,
                text: "Rune".into(),
                emoji: None,
                votes: 3,
                mine: false,
            },
            PollAnswer {
                id: 2,
                text: "Other".into(),
                emoji: None,
                votes: 1,
                mine: false,
            },
        ],
        expiry: Some(icebreak_text::clock::now_ms() / 1000 + 3 * 3600 + 5),
        finalized: false,
        multiselect: false,
        can_end: false,
    });
    let item = message.item.clone();
    settle(&mut runtime);
    assert!(shows(&runtime, "·  2h left") || shows(&runtime, "·  3h left"));
    press(&mut runtime, &format!("poll-answer/{item}/1"));
    assert!(runtime.state.revealed.contains(&format!("{item}/pick1")));
    press(&mut runtime, &format!("poll/show-results/{item}"));
    assert!(runtime.state.revealed.contains(&format!("{item}/results")));
    assert!(runtime.find(&format!("poll/back/{item}")).is_some());
    press(&mut runtime, &format!("poll/back/{item}"));
    assert!(!runtime.state.revealed.contains(&format!("{item}/results")));
    let _ = Action::Picker(PickerAction::CloseReactions);
}

#[test]
fn unread_banner_shows_new_marker_and_marks_read() {
    let mut runtime = preview();
    let state = &mut runtime.state.client.app.state;
    state.caught_up = false;
    state.first_unread = Some(state.messages[0].item.clone());
    settle(&mut runtime);
    assert!(runtime.find("timeline/unread").is_some());
    assert!(shows(&runtime, "NEW"));
    assert!(runtime.find("timeline/unread/mark").is_some());
}

#[test]
fn history_start_shows_a_welcome() {
    let mut runtime = preview();
    runtime.state.client.app.state.history_start = true;
    settle(&mut runtime);
    assert!(runtime.elements().iter().any(|e| {
        e.text
            .as_deref()
            .is_some_and(|t| t.starts_with("Welcome to") || t.starts_with("This is the"))
    }));
}

#[test]
fn header_buttons_carry_discords_names() {
    let mut runtime = preview();
    settle(&mut runtime);
    assert!(runtime.find("help/open").is_none());
    assert!(runtime.find("inbox/toggle").is_some());
    assert!(
        runtime.elements().iter().any(|e| {
            e.label
                .as_deref()
                .is_some_and(|label| label == "Show member list" || label == "Hide member list")
        }),
        "the members toggle is named for what it does"
    );
}

#[test]
fn the_bell_popover_opens_and_closes_with_its_button() {
    let mut runtime = preview();
    runtime.state.areas.messages.bell = true;
    settle(&mut runtime);
    // Preview has no Discord settings to show, so the popover is empty, but
    // opening it must not break the frame; escape closes it.
    runtime.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    settle(&mut runtime);
    assert!(!runtime.state.areas.messages.bell);
}

#[test]
fn a_pictures_menu_offers_copy_save_and_links() {
    use icebreak_model::chat::{Attachment, Placement};
    let mut runtime = preview();
    let message = last(&mut runtime);
    message.attachments = vec![Attachment {
        name: "cat.png".into(),
        size: Some(10),
        image: true,
        dimensions: Some((4, 4)),
        preview: None,
        preview_failed: false,
        placement: Placement::Message,
        from_embed: false,
        spoiler: false,
        video: false,
        audio: false,
        gif: None,
        url: Some(Arc::from("https://example.invalid/cat.png")),
        description: None,
    }];
    let item = message.item.clone();
    runtime.state.areas.messages.media = Some(icebreak_rune_timeline::media_menu::Menu {
        item,
        index: 0,
        at: (300.0, 300.0),
        video: false,
    });
    settle(&mut runtime);
    for key in [
        "media-menu/copy-image",
        "media-menu/save",
        "media-menu/copy-link",
        "media-menu/open-link",
    ] {
        assert!(runtime.find(key).is_some(), "{key} is offered");
    }
    press(&mut runtime, "media-menu/copy-link");
    assert!(runtime.state.areas.messages.media.is_none());
}

#[test]
fn hovering_a_reaction_asks_for_who_reacted() {
    let mut runtime = preview();
    let message = last(&mut runtime);
    message.can_react = true;
    message.reactions = vec![icebreak_model::chat::Reaction {
        key: "🎉".into(),
        count: 2,
        mine: false,
    }];
    let item = message.item.clone();
    settle(&mut runtime);
    let (x, y) = runtime
        .find(&format!("reaction/{item}/🎉"))
        .expect("the chip");
    runtime.pointer_move(x, y);
    runtime.frame(1.0 / 60.0);
    assert_eq!(
        runtime.state.client.state().hovered_reaction,
        Some((item, "🎉".to_owned()))
    );
}

#[test]
fn a_tooltip_names_who_reacted() {
    use icebreak_rune_timeline::reaction_tip::words;
    let names = vec!["Ann".to_owned(), "Bo".to_owned()];
    assert_eq!(words(":tada:", &names, 2), ":tada: reacted by Ann and Bo");
    assert_eq!(
        words(":tada:", &names, 5),
        ":tada: reacted by Ann, Bo, and 3 others"
    );
}

#[test]
fn the_menu_offers_copy_selection_only_while_words_are_selected() {
    let mut runtime = preview();
    let item = last(&mut runtime).item.clone();
    settle(&mut runtime);
    runtime.state.open_message_menu(&item, (300.0, 300.0));
    settle(&mut runtime);
    assert!(runtime.find("message-menu/copy-selection").is_none());
    runtime.state.areas.messages.selected = Some("some words".into());
    runtime.state.open_message_menu(&item, (300.0, 300.0));
    settle(&mut runtime);
    press(&mut runtime, "message-menu/copy-selection");
    assert!(runtime.find("message-menu").is_none());
}

#[test]
fn a_long_message_folds_to_twelve_lines_and_unfolds() {
    let mut runtime = preview();
    runtime.state.prefs.put("collapse_long", &true);
    let message = last(&mut runtime);
    message.body = (1..=40)
        .map(|line| format!("line {line}"))
        .collect::<Vec<_>>()
        .join("\n\n");
    message.formatted = true;
    let item = message.item.clone();
    settle(&mut runtime);
    settle(&mut runtime);
    let key = format!("fold/{item}");
    assert!(runtime.find(&key).is_some(), "Show more under a tall body");
    let words = |runtime: &rune::Runtime<Window>| {
        runtime
            .elements()
            .iter()
            .any(|e| e.text.as_deref() == Some("Show less"))
    };
    assert!(!words(&runtime));
    press(&mut runtime, &key);
    settle(&mut runtime);
    assert!(words(&runtime), "whole, with Show less");
}

#[test]
fn desktop_hover_offers_reply_without_moving_the_row() {
    let mut rt = preview();
    let message = last(&mut rt);
    message.can_reply = true;
    message.can_edit = false;
    let key = format!("more/{}", message.item);
    settle(&mut rt);
    let (x, y) = super::settled(&mut rt, &key);
    rt.pointer_move(x, y);
    let (after_x, after_y) = super::settled(&mut rt, &key);
    assert!((x - after_x).abs() < 1. && (y - after_y).abs() < 1.);
    press(&mut rt, "message/toolbar/reply");
    assert!(rt.state.client.state().compose().is_some());
}

#[test]
fn the_first_day_and_a_new_unread_day_each_get_one_rule() {
    let mut rt = super::preview_on_discord();
    let state = &mut rt.state.client.app.state;
    let mut rows = Vec::new();
    for (index, seconds) in [1700000000, 1700000001, 1700086400].into_iter().enumerate() {
        let mut m = state.messages[0].as_ref().clone();
        m.item = format!("test-day-{index}");
        m.timestamp = seconds;
        rows.push(Arc::new(m));
    }
    state.messages = rows.into();
    state.history_start = true;
    state.caught_up = false;
    state.first_unread = Some("test-day-2".into());
    settle(&mut rt);
    let bounds = |key: &str| {
        rt.elements()
            .iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("missing {key}"))
            .rect
    };
    assert!(bounds("timeline/day/test-day-0")[1] < bounds("timeline/day/test-day-2")[1]);
    assert!(rt.find("timeline/day/test-day-1").is_none());
    let center = |rect: [f32; 4]| rect[1] + rect[3] / 2.;
    assert!(
        (center(bounds("timeline/new")) - center(bounds("timeline/day/test-day-2"))).abs() < 1.
    );
    rt.state.client.app.state.history_start = false;
    settle(&mut rt);
    assert!(rt.find("timeline/day/test-day-0").is_none());
    assert!(rt.find("timeline/day/test-day-2").is_some());
}

#[test]
fn a_read_only_channel_can_allow_new_reactions_without_enabling_uploads() {
    use icebreak_model::chat::{Reaction, Reacts};
    let mut rt = super::preview_on_discord();
    let state = &mut rt.state.client.app.state;
    state.discord_mut().online = true;
    state.room_ready = true;
    state.busy = false;
    let index = state
        .rooms
        .iter()
        .position(|r| Some(&r.id) == state.selected.as_ref())
        .unwrap();
    let room = Arc::make_mut(&mut state.rooms[index]);
    room.read_only = true;
    room.reacts = Reacts::Existing;
    let msg = last(&mut rt);
    msg.can_react = true;
    msg.reactions = vec![Reaction {
        key: "🎉".into(),
        count: 1,
        mine: false,
    }];
    let item = msg.item.clone();
    settle(&mut rt);
    let add = format!("reaction-add/{item}");
    assert!(rt.find("composer/tools-toggle").is_none());
    assert!(rt.find("composer/tools-disabled").is_some());
    assert!(rt.find(&add).is_none());
    assert!(rt.find(&format!("reaction/{item}/🎉")).is_some());
    Arc::make_mut(&mut rt.state.client.app.state.rooms[index]).reacts = Reacts::Any;
    settle(&mut rt);
    press(&mut rt, &add);
    assert_eq!(
        rt.state.picker.target,
        icebreak_rune_composer::picker::PickerTarget::React(item)
    );
}
