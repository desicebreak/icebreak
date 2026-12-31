//! An emoji in a message and a message's sticker open their card, and emoji
//! beside each other stand as close as they were written.

use std::sync::Arc;

use icebreak_model::chat::{Attachment, ChatMessage, CustomEmoji, Placement};
use icebreak_text::rich::{Mark, Marked};
use rune::{Key, KeyEvent, Mods, Runtime};

use super::{animate_kinds::two_frames, press, preview_on_discord};
use crate::window::Window;

const PICTURE: &str = "https://cdn.discordapp.com/emojis/7.webp?size=48&animated=true";

fn last(runtime: &mut Runtime<Window>) -> &mut ChatMessage {
    let messages = Arc::make_mut(&mut runtime.state.client.app.state.messages);
    Arc::make_mut(messages.last_mut().expect("a message"))
}

fn settle(runtime: &mut Runtime<Window>) {
    runtime.invalidate();
    for _ in 0..6 {
        runtime.frame(1.0 / 60.0);
    }
}

fn escape(runtime: &mut Runtime<Window>) {
    runtime.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    settle(runtime);
}

fn says(runtime: &Runtime<Window>, words: &str) -> bool {
    let elements = runtime.elements();
    let mut texts = elements
        .iter()
        .filter_map(|element| element.text.as_deref());
    texts.any(|text| text.contains(words))
}

#[test]
fn a_custom_emoji_opens_its_card_and_touches_the_one_beside_it() {
    let mut runtime = preview_on_discord();
    let pictures = &mut runtime.state.client.app.state.pictures;
    pictures.insert(PICTURE.into(), Arc::new(two_frames()));
    let message = last(&mut runtime);
    message.body = ":party::party:".into();
    message.formatted = true;
    message.attachments.clear();
    message.emoji = vec![CustomEmoji {
        text: ":party:".into(),
        id: "7".into(),
        animated: true,
        usable: true,
        picture: PICTURE.into(),
    }];
    message.marks = [0, 7]
        .map(|at| Mark {
            at,
            len: 7,
            what: Marked::Emoji(0),
        })
        .into();
    let item = message.item.clone();
    settle(&mut runtime);
    let rect = |runtime: &Runtime<Window>, beside: usize| {
        let key = format!("inline-emoji/{item}/0/{beside}");
        let elements = runtime.elements();
        let mut found = elements.iter();
        let found = found.find(|element| element.key.as_deref() == Some(&key));
        found.unwrap_or_else(|| panic!("{key}")).rect
    };
    let (first, second) = (rect(&runtime, 0), rect(&runtime, 1));
    assert!(
        (first[0] + first[2] - second[0]).abs() < 0.01,
        "{first:?} {second:?}"
    );

    press(&mut runtime, &format!("inline-emoji/{item}/0/0"));
    settle(&mut runtime);
    assert!(runtime.find("card/emoji/card").is_some());
    assert!(says(&runtime, "Invite-Only Server"), "no server lists it");
    escape(&mut runtime);
    assert!(runtime.state.areas.menus.emoji_card.is_none());
}

#[test]
fn an_emoji_of_unicodes_opens_its_card() {
    let mut runtime = preview_on_discord();
    let message = last(&mut runtime);
    message.body = "well 😭 then".into();
    message.formatted = true;
    message.marks.clear();
    message.emoji.clear();
    settle(&mut runtime);
    press(&mut runtime, "icebreak:emoji/1f62d");
    settle(&mut runtime);
    assert!(says(&runtime, ":sob:"));
    assert!(says(&runtime, "This is a default emoji."));
}

#[test]
fn a_sticker_opens_its_card_until_its_message_goes() {
    let mut runtime = preview_on_discord();
    let message = last(&mut runtime);
    message.attachments = vec![Attachment {
        name: "wave".into(),
        size: None,
        image: true,
        dimensions: Some((160, 160)),
        preview: None,
        preview_failed: false,
        placement: Placement::Sticker,
        from_embed: false,
        spoiler: false,
        video: false,
        audio: false,
        gif: None,
        description: None,
        url: Some("https://cdn.discordapp.com/stickers/9.png?size=160".into()),
    }];
    let item = message.item.clone();
    settle(&mut runtime);
    press(&mut runtime, &format!("sticker/{item}/0"));
    settle(&mut runtime);
    assert!(says(&runtime, "This sticker is from a server"));
    assert!(runtime.state.client.state().viewer.is_none(), "no viewer");

    last(&mut runtime).attachments.clear();
    settle(&mut runtime);
    assert!(runtime.state.areas.menus.emoji_card.is_none());
}

/// How wide the first emoji of the last message is drawn.
fn emoji_width(runtime: &mut Runtime<Window>, words: &str) -> f32 {
    let message = last(runtime);
    message.body = words.into();
    message.formatted = true;
    message.marks = Vec::new();
    settle(runtime);
    let links = runtime.links("");
    let found = links
        .iter()
        .find(|link| icebreak_app_state::emoji_card::target(&link.id).is_some());
    found.expect("the emoji is a link").lines[0][2]
}

#[test]
fn emoji_alone_are_large_and_beside_words_a_little_over_the_texts() {
    let mut runtime = preview_on_discord();
    let alone = emoji_width(&mut runtime, "😭😭😭");
    assert!((40.0..60.0).contains(&alone), "{alone} alone");
    let beside = emoji_width(&mut runtime, "hello 😭 friend");
    assert!((20.0..28.0).contains(&beside), "{beside} beside words");
    let many = emoji_width(&mut runtime, &"😭".repeat(31));
    assert!((20.0..28.0).contains(&many), "{many} among many");
}
