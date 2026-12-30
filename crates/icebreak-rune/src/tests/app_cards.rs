//! An app's card in a message: its text in Markdown, emoji and pictures.

use std::sync::Arc;

use icebreak_model::chat::{
    Attachment, Beside, ButtonStyle, Card, CardButton, CardRow, ChatMessage, CustomEmoji, Placement,
};
use rune::Runtime;

use super::preview_on_discord;
use crate::window::Window;

fn last(runtime: &mut Runtime<Window>) -> &mut ChatMessage {
    let messages = Arc::make_mut(&mut runtime.state.client.app.state.messages);
    Arc::make_mut(messages.last_mut().expect("preview has messages"))
}

fn settle(runtime: &mut Runtime<Window>) {
    runtime.invalidate();
    for _ in 0..6 {
        runtime.frame(1.0 / 60.0);
    }
}

fn shows(runtime: &Runtime<Window>, words: &str) -> bool {
    runtime
        .elements()
        .iter()
        .any(|e| e.text.as_deref().is_some_and(|text| text.contains(words)) && !e.exiting)
}

/// The element's left, top, width and height.
fn rect(runtime: &Runtime<Window>, key: &str) -> [f32; 4] {
    runtime
        .elements()
        .iter()
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
        .unwrap_or_else(|| panic!("no element {key}"))
        .rect
}

fn picture(name: &str, placement: Placement) -> Attachment {
    Attachment {
        name: name.into(),
        size: Some(10),
        image: true,
        dimensions: Some((400, 300)),
        preview: None,
        preview_failed: false,
        placement,
        from_embed: false,
        spoiler: false,
        video: false,
        audio: false,
        gif: None,
        url: Some(Arc::from("https://example.invalid/picture.png")),
        description: None,
    }
}

#[test]
fn a_card_draws_its_markdown_emoji_and_pictures() {
    let mut runtime = preview_on_discord();
    let face = "https://example.invalid/upvote.png";
    let message = last(&mut runtime);
    message.emoji = vec![CustomEmoji {
        text: ":upvote:".into(),
        id: "7".into(),
        animated: false,
        usable: true,
        picture: face.into(),
    }];
    message.attachments = vec![
        picture("large.png", Placement::Component(1)),
        picture("small.png", Placement::Component(0)),
    ];
    message.cards = vec![Card {
        framed: true,
        color: None,
        from_embed: false,
        spoiler: false,
        rows: vec![
            CardRow::Text {
                text: "**Loud** :upvote: [Link](https://example.invalid)".into(),
                beside: Some(Beside::Thumbnail(0)),
            },
            CardRow::Media(1),
            CardRow::Buttons(vec![CardButton {
                label: ":upvote: 3".into(),
                style: ButtonStyle::Secondary,
                url: None,
                custom_id: Some("up".into()),
                sku_id: None,
                disabled: false,
            }]),
        ],
    }];
    let item = message.item.clone();
    let pictures = &mut runtime.state.client.app.state.pictures;
    pictures.insert(face.into(), super::media::tiny_picture([1, 2, 3, 255]));
    settle(&mut runtime);
    for raw in ["**", "](", ":upvote:", "slot"] {
        assert!(!shows(&runtime, raw), "{raw} shows as it's written");
    }
    let large = rect(&runtime, &format!("image/{item}/0"));
    let small = rect(&runtime, &format!("image/{item}/1"));
    assert!(large[2] > 300.0, "the gallery's picture: {large:?}");
    assert!(small[2] <= 80.0, "the thumbnail: {small:?}");
    assert!(small[1] < large[1], "beside the text over it");
}
