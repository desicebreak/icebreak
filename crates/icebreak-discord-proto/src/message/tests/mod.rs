use serde_json::json;

use super::*;

mod a_member_who_rejoined;
mod mentions_call_on_this;
mod parses_replies;

#[test]
fn a_vr_headset_is_a_platform() {
    let platforms =
        Platforms::parse(&json!({"vr": "idle", "desktop": "online", "other": "online"}));
    assert_eq!(platforms.vr, Some("idle"));
    let each: Vec<_> = platforms.each().collect();
    assert_eq!(each, [("desktop", "online"), ("vr", "idle")]);
}

#[test]
fn a_pin_notice_links_to_the_message_pinned() {
    let notice = parse(&json!({
        "id": "5", "channel_id": "1", "type": 6, "content": "",
        "author": {"id": "2", "username": "bob"},
        "message_reference": {"channel_id": "1", "message_id": "4"},
    }))
    .unwrap();
    assert_eq!(notice.system.as_deref(), Some("pinned a message."));
    assert_eq!(notice.notice, Some(Notice::Pinned(Some("4".into()))));
    let joined = parse(&json!({
        "id": "6", "channel_id": "1", "type": 7, "content": "",
        "author": {"id": "2", "username": "bob"},
    }))
    .unwrap();
    assert_eq!(joined.notice, Some(Notice::Joined));
}

#[test]
fn parses_group_dm_system_notices() {
    let added = parse(&json!({
        "id": "10", "channel_id": "9", "type": 1, "content": "",
        "author": {"id": "2", "username": "bob", "global_name": "Bob"},
        "mentions": [{"id": "3", "username": "cara", "global_name": "Cara"}],
    }))
    .unwrap();
    assert_eq!(added.system.as_deref(), Some("added Cara to the group."));
    assert_eq!(
        added.notice,
        Some(Notice::RecipientAdd(Some(("3".into(), "Cara".into()))))
    );
    assert!(added.undeletable);

    let left = parse(&json!({
        "id": "11", "channel_id": "9", "type": 2, "content": "",
        "author": {"id": "3", "username": "cara"},
        "mentions": [{"id": "3", "username": "cara"}],
    }))
    .unwrap();
    assert_eq!(left.system.as_deref(), Some("left the group."));
    assert_eq!(left.notice, Some(Notice::RecipientRemove(None)));
    assert!(left.undeletable);

    let removed = parse(&json!({
        "id": "12", "channel_id": "9", "type": 2, "content": "",
        "author": {"id": "2", "username": "bob"},
        "mentions": [{"id": "3", "username": "cara", "global_name": "Cara"}],
    }))
    .unwrap();
    assert_eq!(
        removed.system.as_deref(),
        Some("removed Cara from the group.")
    );
    assert_eq!(
        removed.notice,
        Some(Notice::RecipientRemove(Some(("3".into(), "Cara".into()))))
    );

    let renamed = parse(&json!({
        "id": "13", "channel_id": "9", "type": 4, "content": "coup d'état",
        "author": {"id": "2", "username": "bob"},
    }))
    .unwrap();
    assert_eq!(
        renamed.system.as_deref(),
        Some("changed the group name: coup d'état.")
    );
    assert_eq!(
        renamed.notice,
        Some(Notice::ChannelNameChange("coup d'état".into()))
    );
    assert!(renamed.undeletable);

    let cleared = parse(&json!({
        "id": "14", "channel_id": "9", "type": 4, "content": "",
        "author": {"id": "2", "username": "bob"},
    }))
    .unwrap();
    assert_eq!(
        cleared.system.as_deref(),
        Some("removed the custom group name.")
    );
    assert_eq!(
        cleared.notice,
        Some(Notice::ChannelNameChange(String::new()))
    );

    let icon = parse(&json!({
        "id": "15", "channel_id": "9", "type": 5, "content": "",
        "author": {"id": "2", "username": "bob"},
    }))
    .unwrap();
    assert_eq!(icon.system.as_deref(), Some("changed the group icon."));
    assert_eq!(icon.notice, Some(Notice::ChannelIconChange));
    assert!(icon.undeletable);
}

#[test]
fn links_threads_and_shows_a_threads_first_message() {
    let started = parse(&json!({"id": "500", "type": 0, "channel_id": "11",
        "author": {"id": "2", "username": "bob"}, "content": "Who's in?",
        "thread": {"id": "500", "type": 11, "name": "Saturday", "message_count": 4,
                   "thread_metadata": {"archived": true}}}))
    .unwrap();
    assert_eq!(
        started.thread,
        Some(ThreadLink {
            id: "500".into(),
            name: "Saturday".into(),
            messages: 4,
            archived: true,
        })
    );
    let notice = parse(&json!({"id": "600", "type": 18, "channel_id": "11",
        "author": {"id": "2", "username": "bob"}, "content": "Sunday",
        "message_reference": {"channel_id": "700", "guild_id": "10"}}))
    .unwrap();
    assert_eq!(notice.system.as_deref(), Some("started a thread: Sunday."));
    assert_eq!(
        notice.thread.map(|thread| thread.id).as_deref(),
        Some("700")
    );
    // In the thread, its first message is the one it was started from.
    let first = parse(&json!({"id": "501", "type": 21, "channel_id": "500",
        "author": {"id": "2", "username": "bob"}, "content": "",
        "message_reference": {"channel_id": "11", "message_id": "500"},
        "referenced_message": {"id": "500", "type": 0, "channel_id": "11",
            "author": {"id": "2", "username": "bob"}, "content": "Who's in?",
            "thread": {"id": "500", "name": "Saturday"}}}))
    .unwrap();
    assert_eq!(
        (first.id.as_str(), first.channel_id.as_str()),
        ("501", "500")
    );
    assert_eq!(first.content, "Who's in?");
    assert!(first.thread.is_none() && !first.editable && first.undeletable);
    assert!(
        parse(&json!({"id": "502", "type": 21, "channel_id": "500",
        "author": {"id": "2"}, "referenced_message": null}))
        .is_none()
    );
    // A forum post's first message has the post's id, and links to no
    // thread but the one it's in.
    let post = parse(&json!({"id": "800", "type": 0, "channel_id": "800",
        "author": {"id": "2", "username": "bob"}, "content": "An idea",
        "thread": {"id": "800", "name": "Idea"}}))
    .unwrap();
    assert!(post.thread.is_none());
}

#[test]
fn knows_who_may_delete_an_apps_answer_and_a_call() {
    let answer = |owners: Value| {
        parse(&json!({"id": "900", "type": 20, "channel_id": "11",
            "author": {"id": "5", "username": "app", "bot": true}, "content": "Pong",
            "interaction_metadata": {"id": "901", "type": 2,
                "user": {"id": "1", "username": "me"},
                "authorizing_integration_owners": owners}}))
        .unwrap()
    };
    let mine = answer(json!({"1": "1"}));
    assert_eq!(mine.invoker.as_deref(), Some("1"));
    assert_eq!(
        mine.interaction
            .map(|interaction| interaction.id)
            .as_deref(),
        Some("901")
    );
    assert!(!mine.undeletable);
    assert_eq!(
        answer(json!({"0": "10", "1": "1"})).invoker,
        None,
        "installed in the server too"
    );
    assert_eq!(answer(json!({"0": "10"})).invoker, None);
    let call = parse(&json!({"id": "902", "type": 3, "channel_id": "11",
        "author": {"id": "1"}, "call": {"participants": ["1"]}}))
    .unwrap();
    assert!(call.undeletable && call.invoker.is_none());
}

#[test]
fn says_how_long_calls_lasted() {
    // Two minutes after Discord's epoch, as a snowflake.
    let id = snowflake_at(DISCORD_EPOCH_MS + 120_000).to_string();
    let call = |ended: Value| {
        parse(
            &json!({"id": id, "type": 3, "author": {"id": "1"}, "call": {
                "participants": ["1"], "ended_timestamp": ended,
            }}),
        )
        .and_then(|message| message.system)
    };
    assert_eq!(call(Value::Null).as_deref(), Some("started a call."));
    assert_eq!(
        call(json!("2015-01-01T00:07:10+00:00")).as_deref(),
        Some("started a call that lasted 5 minutes.")
    );
    assert_eq!(lasted(10_000), "a few seconds");
    assert_eq!(lasted(50 * 60_000), "an hour");
    assert_eq!(lasted(150 * 60_000), "3 hours");
}

#[test]
fn parses_stickers_and_spoilers() {
    let message = parse(&json!({
        "id": "1300000000000000000",
        "type": 0,
        "content": "look ||https://example.com/cat.gif||",
        "author": {"id": "1", "username": "me"},
        "attachments": [
            {"filename": "SPOILER_cat.png", "url": "https://cdn/c.png", "content_type": "image/png"},
            {"filename": "dog.png", "flags": 8, "url": "https://cdn/d.png", "content_type": "image/png"},
            {"filename": "plain.png", "url": "https://cdn/p.png", "content_type": "image/png"},
        ],
        "embeds": [{"type": "image", "url": "https://example.com/cat.gif",
            "thumbnail": {"url": "https://example.com/cat.gif", "proxy_url": "https://media/cat.gif", "width": 100, "height": 100}}],
        "sticker_items": [
            {"id": "7", "name": "Wave", "format_type": 1},
            {"id": "8", "name": "Dance", "format_type": 4},
            {"id": "9", "name": "Spin", "format_type": 3},
        ],
    }))
    .unwrap();
    let spoilers: Vec<bool> = message.attachments.iter().map(|a| a.spoiler).collect();
    assert_eq!(&spoilers[..3], [true, true, false]);
    assert!(spoilers[3], "a spoiled link's preview is a spoiler too");
    let stickers: Vec<(&str, &str)> = message
        .attachments
        .iter()
        .filter(|attachment| attachment.shown == Shown::Sticker)
        .map(|attachment| (attachment.name.as_str(), &*attachment.url))
        .collect();
    assert_eq!(
        stickers,
        [
            ("Wave", "https://cdn.discordapp.com/stickers/7.png?size=160"),
            (
                "Dance",
                "https://media.discordapp.net/stickers/8.gif?size=160"
            ),
            ("Spin", "https://cdn.discordapp.com/stickers/9.json"),
        ]
    );
    assert_eq!(message.content, "look ||https://example.com/cat.gif||");
}

#[test]
fn a_message_of_components_shows_its_files_only_through_them() {
    let file = |name: &str| {
        json!({"url": format!("https://cdn/{name}"), "proxy_url": format!("https://media/{name}"),
               "width": 10, "height": 10, "content_type": "image/png"})
    };
    let message = parse(&json!({
        "id": "1", "channel_id": "2", "author": {"id": "3", "username": "discord"},
        "content": "", "flags": 1 << 15,
        "attachments": [{"filename": "a.png", "size": 1, "url": "https://cdn/a.png",
                         "proxy_url": "https://media/a.png", "content_type": "image/png"}],
        "components": [{"type": 17, "components": [
            {"type": 10, "content": "Hi"},
            {"type": 12, "items": [{"media": file("a.png")}]},
        ]}],
    }))
    .unwrap();
    assert_eq!(message.components.len(), 1);
    let shown: Vec<_> = message.attachments.iter().map(|a| a.shown).collect();
    assert_eq!(shown, [Shown::Component(0)]);
    // An older message's buttons show under its own files.
    let message = parse(&json!({
        "id": "1", "channel_id": "2", "author": {"id": "3", "username": "bot"},
        "content": "Done",
        "attachments": [{"filename": "a.txt", "size": 1, "url": "https://cdn/a.txt"}],
        "components": [{"type": 1, "components": [
            {"type": 2, "style": 5, "label": "Open", "url": "https://example.com"}]}],
    }))
    .unwrap();
    assert_eq!(message.attachments.len(), 1);
    assert_eq!(message.components[0].rows.len(), 1);
}

#[test]
fn webhook_posts_and_quotes_do_not_change_the_user_cache() {
    let post = json!({
        "id": "1", "channel_id": "2", "webhook_id": "77",
        "author": {"id": "77", "username": "Robin", "avatar": "robin", "bot": true},
        "content": "Hello"
    });
    let mut names = Names::default();
    names.learn_message(
        Some("10"),
        &json!({
            "author": {"id": "3", "username": "ann"},
            "referenced_message": post,
        }),
    );
    assert_eq!(names.name("10", "3"), Some("ann"));
    assert_eq!(names.name("10", "77"), None);
    let message = parse(&post).unwrap();
    let saved = serde_json::to_value(&message).unwrap();
    let loaded: Message = serde_json::from_value(saved).unwrap();
    assert_eq!(Reply::of(&post), Reply::quoting(&loaded));
    assert_eq!(loaded.webhook, message.webhook);

    let mut old = serde_json::to_value(&message).unwrap();
    old.as_object_mut().unwrap().remove("webhook");
    old["webhook_id"] = json!("77");
    let loaded: Message = serde_json::from_value(old).unwrap();
    assert_eq!(loaded.webhook.as_deref(), Some(&Webhook::Id("77".into())));
}

#[test]
fn keeps_the_webhook_a_message_came_from() {
    let message = parse(&json!({
        "id": "1", "channel_id": "2", "webhook_id": "77",
        "author": {"id": "77", "username": "Deploys", "bot": true}, "content": "shipped",
    }))
    .unwrap();
    assert_eq!(message.webhook.as_deref(), Some(&Webhook::Id("77".into())));
    let message = parse(&json!({
        "id": "1", "channel_id": "2",
        "author": {"id": "3", "username": "ann"}, "content": "hi",
    }))
    .unwrap();
    assert_eq!(message.webhook, None);
}

#[test]
fn sound_files_play_by_their_names() {
    let file = |name: &str, sized: bool| {
        let mut file = json!({"filename": name, "size": 1, "url": format!("https://cdn/{name}")});
        if sized {
            file["width"] = json!(640);
            file["height"] = json!(360);
        }
        file
    };
    let message = parse(&json!({
        "id": "1", "channel_id": "2", "author": {"id": "3", "username": "ann"},
        "content": "",
        "attachments": [file("song.MP3", false), file("take.wav", false),
                        file("loop.ogg", false), file("film.ogg", true), file("notes.txt", false)],
    }))
    .unwrap();
    let audio: Vec<_> = message.attachments.iter().map(|a| a.audio).collect();
    assert_eq!(audio, [true, true, true, false, false]);
}
