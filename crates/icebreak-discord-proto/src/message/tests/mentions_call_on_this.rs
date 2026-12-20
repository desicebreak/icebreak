use super::*;

#[test]
pub(super) fn mentions_call_on_this_account_as_discord_highlights_them() {
    let me = "1";
    let message = |extra: Value| {
        let mut value = json!({"id": "500", "channel_id": "11", "type": 0,
            "author": {"id": "2", "username": "bob"}, "content": "hi"});
        value
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        parse(&value).unwrap()
    };
    let server = ServerMarks {
        roles: vec!["30".into()],
        ..Default::default()
    };
    let pings = |extra: Value| message(extra).mentions_me(me, Some(&server));
    assert!(!pings(json!({})));
    assert!(pings(
        json!({"mentions": [{"id": "1", "username": "alice"}]})
    ));
    assert!(!pings(
        json!({"mentions": [{"id": "3", "username": "carol"}]})
    ));
    assert!(pings(json!({"mention_roles": ["30"]})), "Alice's role");
    assert!(!pings(json!({"mention_roles": ["31"]})));
    assert!(pings(json!({"mention_everyone": true})));
    let reply = |author: &str| {
        json!({"type": 19, "referenced_message": {"id": "400",
            "author": {"id": author, "username": "someone"}, "content": "plan"}})
    };
    assert!(pings(reply("1")), "a reply to Alice, pinging her or not");
    assert!(!pings(reply("3")));
    // A reply to her calls on her, as Discord tints it, when it pings her
    // (which lists her in `mentions`), and not when its ping is off.
    let names = |extra: Value| message(extra).names_me(me, Some(&server));
    let ping = |content: &str| {
        let mut value = reply("1");
        value["mentions"] = json!([{"id": "1", "username": "alice"}]);
        value["content"] = json!(content);
        value
    };
    assert!(!names(reply("1")));
    assert!(names(ping("sure")), "a ping reply");
    assert!(names(ping("sure <@1>")));
    assert!(names(ping("sure <@!1>")));
    assert!(names(
        json!({"mentions": [{"id": "1", "username": "alice"}]})
    ));
    assert!(message(ping("sure")).replies_to(me));
    assert!(!message(reply("3")).replies_to(me));

    // Her settings can quiet @everyone and roles, but not her name.
    let quiet = ServerMarks {
        suppress_everyone: true,
        suppress_roles: true,
        ..server.clone()
    };
    let quieted = |extra: Value| message(extra).mentions_me(me, Some(&quiet));
    assert!(!quieted(json!({"mention_everyone": true})));
    assert!(!quieted(json!({"mention_roles": ["30"]})));
    assert!(quieted(
        json!({"mentions": [{"id": "1", "username": "alice"}]})
    ));
    // Her own messages don't call on her.
    let own = message(json!({"author": {"id": "1", "username": "alice"},
        "mention_everyone": true}));
    assert!(!own.mentions_me(me, Some(&server)));
    assert!(!own.highlights_me(me, Some(&server)));
    // Naming herself, it's highlighted though it doesn't call on her.
    let named = message(json!({"author": {"id": "1", "username": "alice"},
        "mentions": [{"id": "1", "username": "alice"}], "content": "<@1>"}));
    assert!(!named.mentions_me(me, Some(&server)));
    assert!(named.highlights_me(me, Some(&server)));
    // A DM has no server: @everyone means nothing there.
    assert!(!message(json!({"mention_everyone": true})).mentions_me(me, None));
}

#[test]
pub(super) fn discords_own_account_is_official_until_a_user_says_otherwise() {
    assert!(is_official(&json!({"id": "1", "system": true})));
    assert!(is_official(&json!({"id": "1", "public_flags": 1 << 12})));
    assert!(!is_official(&json!({"id": "1", "public_flags": 64})));
    let mut names = Names::default();
    names.learn_user(&json!({"id": "1", "username": "Discord", "system": true}));
    assert!(names.is_official("1"));
    // A partial user object says nothing of it.
    names.learn_user(&json!({"id": "1"}));
    assert!(names.is_official("1"));
    names.learn_user(&json!({"id": "1", "public_flags": 0}));
    assert!(!names.is_official("1"));
    assert!(!names.is_official("2"));
}

#[test]
pub(super) fn timestamps_in_plain_text_become_times() {
    let at = 1_791_295_500;
    let time = timestamp(at, Some("t"));
    assert_eq!(
        render_timestamps(&format!("My 12AM is your <t:{at}:t>!")),
        format!("My 12AM is your {time}!")
    );
    assert_eq!(render_timestamps("<t:nope> and <t:1"), "<t:nope> and <t:1");
    // As Discord's client leaves them: another style, a time past 17
    // digits, or one it can't place.
    for tag in [
        "<t:1:x>",
        "<t:1:R:x>",
        "<t:123456789012345678>",
        "<t:99999999999999999>",
        "<t:+1>",
    ] {
        assert_eq!(render_timestamps(tag), tag);
    }
    assert_ne!(render_timestamps("<t:-86400:d>"), "<t:-86400:d>");
}

#[test]
pub(super) fn timestamps_show_their_style() {
    let at = 1_791_295_500;
    let local = local(at);
    let day_first = TimestampFormat::DEFAULT;
    let month_first = TimestampFormat {
        twelve_hour: true,
        short_date: "%m/%d/%Y",
        long_date: "%B %-d, %Y",
    };
    let shown = |style, format| timestamp_at(at, style, at, format);
    let written = |pattern: &str| local.format(pattern).to_string();
    assert_eq!(shown(Some("t"), day_first), written("%H:%M"));
    assert_eq!(shown(Some("T"), day_first), written("%H:%M:%S"));
    assert_eq!(shown(Some("d"), day_first), written("%d/%m/%Y"));
    assert_eq!(shown(Some("D"), day_first), written("%-d %B %Y"));
    assert_eq!(shown(Some("f"), day_first), written("%-d %B %Y %H:%M"));
    assert_eq!(shown(None, day_first), shown(Some("f"), day_first));
    assert_eq!(shown(Some("F"), day_first), written("%A, %-d %B %Y %H:%M"));
    assert_eq!(shown(Some("s"), day_first), written("%d/%m/%Y %H:%M"));
    assert_eq!(shown(Some("S"), day_first), written("%d/%m/%Y %H:%M:%S"));
    // As en-US writes them: month first, on a 12-hour clock.
    assert_eq!(shown(Some("t"), month_first), written("%-I:%M %p"));
    assert_eq!(shown(Some("T"), month_first), written("%-I:%M:%S %p"));
    assert_eq!(shown(Some("d"), month_first), written("%m/%d/%Y"));
    assert_eq!(shown(Some("D"), month_first), written("%B %-d, %Y"));
    assert_eq!(
        shown(Some("f"), month_first),
        written("%B %-d, %Y %-I:%M %p")
    );
    assert_eq!(
        shown(Some("F"), month_first),
        written("%A, %B %-d, %Y %-I:%M %p")
    );
    assert_eq!(shown(Some("s"), month_first), written("%m/%d/%Y %-I:%M %p"));
}

#[test]
pub(super) fn relative_timestamps_use_discords_thresholds() {
    let at = 1_791_295_500;
    let ago = |seconds: i64| timestamp_at(at, Some("R"), at + seconds, TimestampFormat::DEFAULT);
    let (minute, hour, day) = (60, 3600, 86_400);
    assert_eq!(ago(10), "a few seconds ago");
    assert_eq!(ago(55), "a few seconds ago", "under a minute");
    assert_eq!(ago(-60), "in a minute");
    assert_eq!(ago(89), "a minute ago");
    assert_eq!(ago(5 * minute), "5 minutes ago");
    assert_eq!(ago(50 * minute), "50 minutes ago", "minutes count to 59");
    assert_eq!(ago(59 * minute), "59 minutes ago");
    assert_eq!(ago(60 * minute), "an hour ago");
    assert_eq!(ago(-3 * hour), "in 3 hours");
    assert_eq!(ago(21 * hour), "21 hours ago");
    assert_eq!(ago(22 * hour), "a day ago");
    assert_eq!(ago(10 * day), "10 days ago");
    assert_eq!(ago(25 * day), "25 days ago");
    assert_eq!(ago(26 * day), "a month ago");
    assert_eq!(ago(-90 * day), "in 3 months");
    assert_eq!(ago(320 * day), "a year ago");
    assert_eq!(ago(3 * 365 * day), "3 years ago");
}

#[test]
pub(super) fn replies_mark_image_uploads_from_the_reference_or_the_loaded_message() {
    for (caption, kind, has_image) in [
        ("", "image/png", true),
        ("garden", "image/jpeg", true),
        ("", "video/mp4", false),
    ] {
        let original = json!({
            "id": "42", "channel_id": "11", "author": {"id": "2", "username": "ann"},
            "content": caption,
            "attachments": [
                {"filename": "notes.txt", "url": "https://cdn/notes.txt", "content_type": "text/plain"},
                {"filename": "media", "url": "https://cdn/media", "content_type": kind}
            ]
        });
        let reply = Reply::of(&original);
        assert_eq!(reply, Reply::quoting(&parse(&original).unwrap()));
        assert!(
            matches!(reply, Reply::Message { content, has_image: image, .. }
            if content == caption && image == has_image)
        );
    }
}

#[test]
pub(super) fn replies_preserve_static_and_animated_custom_emoji_markup() {
    let message = parse(&json!({
        "id": "1300000000000000010",
        "channel_id": "11",
        "type": 19,
        "content": "replying",
        "author": {"id": "1", "username": "me"},
        "referenced_message": {
            "id": "1300000000000000001",
            "author": {"id": "2", "username": "desu"},
            "content": "<:AMkiss:123> and <a:party:7>",
        },
    }))
    .unwrap();
    let Some(Reply::Message { content, .. }) = message.reply else {
        panic!("expected reply message");
    };
    assert_eq!(content, "<:AMkiss:123> and <a:party:7>");
    assert_eq!(
        custom_emoji(&content),
        [
            CustomEmoji {
                name: "AMkiss".into(),
                id: "123".into(),
                animated: false,
            },
            CustomEmoji {
                name: "party".into(),
                id: "7".into(),
                animated: true,
            },
        ]
    );
    let original = Message {
        id: "42".into(),
        author_id: "2".into(),
        author: "desu".into(),
        content,
        ..Default::default()
    };
    assert!(matches!(
        Reply::quoting(&original),
        Reply::Message { content, .. } if content == "<:AMkiss:123> and <a:party:7>"
    ));
}

#[test]
pub(super) fn component_embeds_parse_as_embed_cards_and_respect_suppression_and_spoilers() {
    let embed = json!({
        "type": "components",
        "url": "https://www.oginstagram.com/reel/DgtpzXKAnrs/",
        "components": [{
            "type": 17,
            "accent_color": 16711785,
            "components": [
                {
                    "type": 9,
                    "components": [{"type": 10, "content": "**udn.com**\n[@myudn](https://www.instagram.com/myudn/)"}],
                    "accessory": {
                        "type": 11,
                        "media": {
                            "url": "https://www.oginstagram.com/offload/avatar",
                            "proxy_url": "https://images-ext-1.discordapp.net/external/a/https/www.oginstagram.com/offload/avatar",
                            "width": 150,
                            "height": 150,
                        },
                    },
                },
                {
                    "type": 12,
                    "items": [{
                        "media": {
                            "url": "https://www.oginstagram.com/offload/1",
                            "proxy_url": "https://images-ext-1.discordapp.net/external/b/https/www.oginstagram.com/offload/1",
                            "width": 720,
                            "height": 1280,
                            "content_type": "video/mp4",
                        },
                    }],
                },
                {
                    "type": 9,
                    "components": [{"type": 10, "content": "-# OGInstagram"}],
                    "accessory": {
                        "type": 2,
                        "style": 5,
                        "url": "https://www.instagram.com/reel/DgtpzXKAnrs/",
                        "label": "Instagram",
                    },
                },
            ],
        }],
    });

    let message = parse(&json!({
        "id": "1300000000000000020",
        "channel_id": "11",
        "type": 0,
        "content": "https://www.oginstagram.com/reel/DgtpzXKAnrs/",
        "author": {"id": "1", "username": "ermiana"},
        "embeds": [embed],
    }))
    .unwrap();
    assert_eq!(message.components.len(), 1);
    assert!(message.components[0].framed);
    assert!(message.components[0].from_embed);
    assert_eq!(message.components[0].color, Some(16711785));
    assert_eq!(message.components[0].rows.len(), 3);
    assert_eq!(message.attachments.len(), 2);
    assert!(
        message
            .attachments
            .iter()
            .all(|a| a.from_embed && !a.spoiler)
    );
    assert!(
        message.attachments[0]
            .url
            .starts_with("https://images-ext-1.discordapp.net/")
    );
    assert_eq!(
        message.attachments[1].video_url.as_deref(),
        Some("https://images-ext-1.discordapp.net/external/b/https/www.oginstagram.com/offload/1")
    );

    let spoiled = parse(&json!({
        "id": "1300000000000000021",
        "channel_id": "11",
        "type": 0,
        "content": "||https://www.oginstagram.com/reel/DgtpzXKAnrs/||",
        "author": {"id": "1", "username": "ermiana"},
        "embeds": [embed],
    }))
    .unwrap();
    assert!(spoiled.components[0].spoiler);
    assert!(spoiled.attachments.iter().all(|a| !a.spoiler));

    let suppressed = parse(&json!({
        "id": "1300000000000000022",
        "channel_id": "11",
        "type": 0,
        "flags": SUPPRESS_EMBEDS,
        "content": "https://www.oginstagram.com/reel/DgtpzXKAnrs/",
        "author": {"id": "1", "username": "ermiana"},
        "embeds": [embed],
    }))
    .unwrap();
    assert!(suppressed.components.is_empty());
    assert!(suppressed.attachments.is_empty());
}

/// A presence's `client_status` is kept per person, an empty one forgets
/// them, and a status Discord doesn't send on a client isn't one.
#[test]
pub(super) fn platforms_come_from_client_status() {
    let mut names = Names::default();
    names.learn_platforms(
        "7",
        &json!({ "desktop": "online", "mobile": "idle", "web": "x" }),
    );
    let platforms = names.platforms("7").expect("learned");
    assert_eq!(
        platforms.each().collect::<Vec<_>>(),
        [("desktop", "online"), ("mobile", "idle")]
    );
    names.learn_platforms("7", &json!({}));
    assert_eq!(names.platforms("7"), None);
    assert_eq!(names.platforms("not an id"), None);
}
