use serde_json::json;

use super::*;

fn picture(name: &str) -> Value {
    json!({
        "url": format!("https://cdn.discordapp.com/attachments/1/2/{name}"),
        "proxy_url": format!("https://media.discordapp.net/attachments/1/2/{name}"),
        "width": 800, "height": 600, "content_type": "image/png",
    })
}

#[test]
fn channel_select_preserves_its_type_filter() {
    let row = select(
        &serde_json::json!({"type": 8, "custom_id": "channel", "channel_types": [0, 5]}),
        false,
    );
    assert!(matches!(row, Row::Select { channel_types, .. } if channel_types == [0, 5]));
}

#[test]
fn containers_become_framed_cards_and_loose_components_share_one() {
    let parsed = parse(&json!([
        {"type": 10, "content": "Above"},
        {"type": 17, "accent_color": 0x5865f2, "components": [
            {"type": 10, "content": "# Hello"},
            {"type": 14, "divider": false, "spacing": 2},
            {"type": 9, "components": [{"type": 10, "content": "One"}, {"type": 10, "content": "Two"}],
             "accessory": {"type": 11, "media": picture("thumb.png")}},
            {"type": 12, "items": [{"media": picture("a.png")}, {"media": picture("b.png"), "spoiler": true}]},
            {"type": 13, "file": {"url": "https://cdn.discordapp.com/attachments/1/2/notes.txt"},
             "name": "notes.txt", "size": 12},
            {"type": 1, "components": [
                {"type": 2, "style": 5, "label": "Read more", "url": "https://discord.com/blog"},
                {"type": 2, "style": 1, "label": "Accept", "custom_id": "yes", "emoji": {"name": "👍"}},
                {"type": 2, "style": 6, "sku_id": "1"},
            ]},
        ]},
        {"type": 20},
        {"type": 21},
        {"type": 1, "components": [{"type": 3, "custom_id": "pick", "placeholder": "Pick one",
                                     "options": [{"label": "A", "value": "a"}]}]},
    ]));
    assert_eq!(parsed.cards.len(), 3);
    let (above, card, below) = (&parsed.cards[0], &parsed.cards[1], &parsed.cards[2]);
    assert!(!above.framed && !below.framed && card.framed);
    assert_eq!(card.color, Some(0x5865f2));
    assert_eq!(
        card.rows[..3],
        [
            Row::Text {
                text: "# Hello".into(),
                beside: None
            },
            Row::Separator {
                divider: false,
                large: true
            },
            Row::Text {
                text: "One\nTwo".into(),
                beside: Some(Beside::Thumbnail(0))
            },
        ]
    );
    assert_eq!(card.rows[3..5], [Row::Media(1), Row::Media(2)]);
    let Row::Buttons(buttons) = &card.rows[5] else {
        panic!("a row of buttons");
    };
    assert_eq!(buttons.len(), 3);
    assert_eq!(buttons[0].url.as_deref(), Some("https://discord.com/blog"));
    assert_eq!(buttons[1].emoji.as_deref(), Some("👍"));
    assert_eq!(buttons[1].url, None);
    assert_eq!(buttons[1].custom_id.as_deref(), Some("yes"));
    assert_eq!(buttons[2].style, Style::Premium);
    assert_eq!(buttons[2].sku_id.as_deref(), Some("1"));
    // Two kinds Icebreak doesn't know are told of once.
    assert_eq!(
        below.rows,
        [
            Row::Unknown,
            Row::Select {
                text: "Pick one".into(),
                disabled: false,
                kind: 3,
                custom_id: "pick".into(),
                options: vec![SelectOption {
                    label: "A".into(),
                    value: "a".into(),
                    description: None,
                    default: false,
                    emoji: None,
                }],
                defaults: vec![],
                channel_types: vec![],
                min_values: 1,
                max_values: 1,
            }
        ]
    );
    let media: Vec<_> = parsed
        .media
        .iter()
        .map(|media| (media.name.as_str(), media.shown, media.spoiler))
        .collect();
    assert_eq!(
        media,
        [
            ("thumb.png", Shown::Component(0), false),
            ("a.png", Shown::Component(1), false),
            ("b.png", Shown::Component(1), true),
            ("notes.txt", Shown::Component(2), false),
        ]
    );
    assert!(parsed.media[0].preview_url.is_some());
    assert_eq!(parsed.media[3].preview_url, None);
    assert_eq!(parsed.media[3].size, Some(12));
}

#[test]
fn options_keep_their_emoji_and_pictures_their_alt_text() {
    let parsed = parse(&json!([
        {"type": 9, "components": [{"type": 10, "content": "Build"}],
         "accessory": {"type": 11, "media": picture("t.png"), "description": "A green tick"}},
        {"type": 12, "items": [{"media": picture("a.png"), "description": " Before "},
                               {"media": picture("b.png"), "description": ""}]},
        {"type": 1, "components": [{"type": 3, "custom_id": "env", "options": [
            {"label": "Staging", "value": "s", "emoji": {"name": "🧪"}, "default": true},
            {"label": "Live", "value": "l", "emoji": {"id": "5", "name": "live", "animated": true}},
        ]}]},
    ]));
    let alt: Vec<_> = parsed
        .media
        .iter()
        .map(|media| media.description.as_deref())
        .collect();
    assert_eq!(alt, [Some("A green tick"), Some("Before"), None]);
    let Row::Select { text, options, .. } = &parsed.cards[0].rows[2] else {
        panic!("a select menu");
    };
    assert_eq!(text, "🧪 Staging");
    assert_eq!(options[0].emoji.as_deref(), Some("🧪"));
    assert_eq!(options[1].emoji.as_deref(), Some("<a:live:5>"));
}

#[test]
fn a_spoiler_container_covers_its_pictures() {
    let parsed = parse(&json!([
        {"type": 17, "spoiler": true, "components": [
            {"type": 12, "items": [{"media": picture("a.png")}]},
        ]},
    ]));
    assert!(parsed.media[0].spoiler);
}

#[test]
fn videos_play_from_their_address_with_a_poster() {
    let parsed = parse(&json!([
        {"type": 12, "items": [{"media": {
            "url": "https://cdn.discordapp.com/attachments/1/2/clip.mp4",
            "proxy_url": "https://media.discordapp.net/attachments/1/2/clip.mp4",
            "width": 1280, "height": 720, "content_type": "video/mp4"}}]},
    ]));
    let video = &parsed.media[0];
    assert!(!video.image);
    assert_eq!(
        video.video_url.as_deref(),
        Some("https://cdn.discordapp.com/attachments/1/2/clip.mp4")
    );
    assert!(
        video
            .preview_url
            .as_deref()
            .unwrap()
            .contains("format=webp")
    );
}

#[test]
fn only_link_buttons_are_active_in_a_component_embed() {
    let mut parsed = Parsed::default();
    parsed.append(&json!([
        {"type": 1, "components": [
            {"type": 2, "style": 5, "label": "Link", "url": "https://example.com", "custom_id": "unused"},
            {"type": 2, "style": 1, "label": "Action", "custom_id": "button"}
        ]},
        {"type": 1, "components": [{"type": 3, "custom_id": "select"}]}
    ]), true);
    let rows = &parsed.cards[0].rows;
    let Row::Buttons(buttons) = &rows[0] else {
        panic!("expected buttons")
    };
    assert!(!buttons[0].disabled && buttons[0].custom_id.is_none());
    assert_eq!(buttons[0].url.as_deref(), Some("https://example.com"));
    assert!(buttons[1].disabled);
    assert!(matches!(rows[1], Row::Select { disabled: true, .. }));
}

#[test]
fn component_embeds_use_proxy_urls_and_do_not_collide_with_message_slots() {
    let mut parsed = parse(&json!([
        {"type": 12, "items": [{"media": picture("top.png")}]},
    ]));
    parsed.append(
        &json!([
            {"type": 17, "accent_color": 16711785, "components": [
                {"type": 9, "components": [{"type": 10, "content": "**udn.com**"}],
                 "accessory": {"type": 11, "media": {
                     "url": "https://www.oginstagram.com/offload/avatar",
                     "proxy_url": "https://images-ext-1.discordapp.net/external/a/https/www.oginstagram.com/offload/avatar",
                 }}},
                {"type": 12, "items": [{"media": {
                    "url": "https://www.oginstagram.com/offload/1",
                    "proxy_url": "https://images-ext-1.discordapp.net/external/b/https/www.oginstagram.com/offload/1",
                    "width": 720, "height": 1280, "content_type": "video/mp4",
                }}]},
            ]},
        ]),
        true,
    );
    assert_eq!(parsed.cards.len(), 2);
    assert!(!parsed.cards[0].from_embed);
    assert!(parsed.cards[1].from_embed);
    assert_eq!(parsed.cards[1].color, Some(16711785));
    assert_eq!(parsed.media.len(), 3);
    assert_eq!(parsed.media[0].shown, Shown::Component(0));
    assert!(!parsed.media[0].from_embed);
    assert_eq!(parsed.media[1].shown, Shown::Component(1));
    assert!(parsed.media[1].from_embed);
    assert!(
        parsed.media[1]
            .url
            .starts_with("https://images-ext-1.discordapp.net/")
    );
    assert!(parsed.media[1].preview_url.is_some());
    assert_eq!(parsed.media[2].shown, Shown::Component(2));
    assert!(parsed.media[2].from_embed);
    assert_eq!(
        parsed.media[2].video_url.as_deref(),
        Some("https://images-ext-1.discordapp.net/external/b/https/www.oginstagram.com/offload/1")
    );
}
