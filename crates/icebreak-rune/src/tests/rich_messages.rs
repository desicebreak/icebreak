//! Headless tests for how a message's rich text is drawn: the extras Icebreak
//! adds to Discord's Markdown, their switch in Settings, and spoilers.

use std::sync::Arc;

use icebreak_model::chat::ChatMessage;
use icebreak_text::spoiler;

use super::{press, preview_on_discord};
use crate::window::Window;

fn last(runtime: &mut rune::Runtime<Window>) -> &mut ChatMessage {
    let messages = Arc::make_mut(&mut runtime.state.client.app.state.messages);
    Arc::make_mut(messages.last_mut().expect("preview has messages"))
}

fn say(runtime: &mut rune::Runtime<Window>, body: &str) -> String {
    let message = last(runtime);
    message.body = body.into();
    message.formatted = true;
    message.marks.clear();
    message.mentions.clear();
    message.emoji.clear();
    let item = message.item.clone();
    settle(runtime);
    item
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

const TABLE: &str = "| name | score |\n|---|--:|\n| ada | 10 |";

#[test]
fn a_table_is_drawn_in_cells_and_the_setting_shows_it_as_typed() {
    let mut runtime = preview_on_discord();
    say(&mut runtime, TABLE);
    assert!(shows(&runtime, "name") && shows(&runtime, "ada"), "cells");
    assert!(!shows(&runtime, TABLE));
    runtime.state.prefs.put("extra_formatting", &false);
    say(&mut runtime, TABLE);
    assert!(shows(&runtime, TABLE), "as Discord shows it");
    assert!(!shows(&runtime, "ada"));
}

#[test]
fn a_task_list_shows_its_text_beside_a_box() {
    let mut runtime = preview_on_discord();
    say(&mut runtime, "- [x] shipped\n- [ ] next");
    assert!(shows(&runtime, "shipped") && shows(&runtime, "next"));
    runtime.state.prefs.put("extra_formatting", &false);
    say(&mut runtime, "- [x] shipped");
    assert!(shows(&runtime, "[x] shipped"));
}

#[test]
fn a_spoiler_shows_a_placeholder_until_it_is_pressed() {
    let mut runtime = preview_on_discord();
    let item = say(&mut runtime, "the ||secret|| ending");
    assert!(shows(&runtime, "the (spoiler) ending"));
    press(&mut runtime, &spoiler::link(&item, 0));
    settle(&mut runtime);
    assert!(shows(&runtime, "the secret ending"));
}

#[test]
fn markdown_in_a_custom_emoji_message_still_applies() {
    let mut runtime = preview_on_discord();
    say(&mut runtime, "**bold** and `code`");
    assert!(shows(&runtime, "bold and code"));
}

#[test]
fn the_composer_says_when_a_discord_message_uses_an_extra() {
    use icebreak_model::network::Network;
    let mut runtime = preview_on_discord();
    let state = &mut runtime.state.client.app.state;
    let selected = state.selected.clone();
    if let Some(room) = state
        .rooms
        .iter_mut()
        .find(|r| Some(&r.id) == selected.as_ref())
    {
        Arc::make_mut(room).network = Network::Discord;
    }
    runtime.state.composer.text = "plain words".into();
    settle(&mut runtime);
    assert!(runtime.find("composer/extras-hint").is_none());
    runtime.state.composer.text = TABLE.into();
    settle(&mut runtime);
    assert!(runtime.find("composer/extras-hint").is_some());
    runtime.state.prefs.put("extra_formatting", &false);
    settle(&mut runtime);
    assert!(runtime.find("composer/extras-hint").is_none());
}
