use super::*;

#[test]
pub(super) fn parses_replies_attachments_and_reactions() {
    let message = parse(&json!({
        "id": "1300000000000000000",
        "channel_id": "11",
        "type": 19,
        "content": "hi <@2>",
        "author": {"id": "1", "username": "me", "global_name": "Me"},
        "member": {"nick": "Captain"},
        "edited_timestamp": "2026-10-06T10:00:00.000000+00:00",
        "referenced_message": {"id": "9", "author": {"id": "2", "username": "ann"}, "content": "hello"},
        "attachments": [{"filename": "cat.png", "size": 10, "url": "https://cdn/cat.png", "content_type": "image/png",
            "proxy_url": "https://media/cat.png?ex=1", "width": 1440, "height": 540},
            {"filename": "clip.mp4", "size": 99, "url": "https://cdn/clip.mp4", "content_type": "video/mp4",
            "proxy_url": "https://media/clip.mp4", "width": 1920, "height": 1080}],
        "reactions": [
            {"emoji": {"id": null, "name": "👍"}, "count": 2, "me": true},
            {"emoji": {"id": "5", "name": "pog", "animated": true}, "count": 1, "me": false},
        ],
    }))
    .unwrap();
    assert_eq!(message.author, "Captain");
    assert!(message.edited && message.editable);
    assert_eq!(
        message.reply,
        Some(Reply::Message {
            id: "9".into(),
            author_id: "2".into(),
            author: "ann".into(),
            webhook: None,
            content: "hello".into(),
            has_image: false,
        })
    );
    assert!(message.attachments[0].image);
    assert_eq!(
        message.attachments[0].preview_url.as_deref(),
        Some("https://media/cat.png?ex=1&animated=true&format=webp&width=550&height=206")
    );
    assert_eq!(
        message.attachments[0].view_url.as_deref(),
        Some("https://media/cat.png?ex=1&animated=true&format=webp&width=1440&height=540"),
        "a small image isn't enlarged"
    );
    // A video plays from the file, its poster from the media proxy.
    let video = &message.attachments[1];
    assert!(!video.image);
    assert_eq!(video.video_url.as_deref(), Some("https://cdn/clip.mp4"));
    assert_eq!(
        video.preview_url.as_deref(),
        Some("https://media/clip.mp4?format=webp&width=550&height=309")
    );
    assert_eq!(video.dimensions, Some((1920, 1080)));
    assert_eq!(message.attachments[0].video_url, None);
    assert_eq!(message.reactions[1].key, ":pog:");
    assert_eq!(message.reactions[1].emoji, "pog:5");
    assert!(message.reactions[1].animated);
    assert_eq!(message.timestamp(), 1_730_014_552);

    let mut message = message;
    message.react("👍", "👍", false, true, false);
    assert_eq!(
        (message.reactions[0].count, message.reactions[0].me),
        (1, false)
    );
    message.react("pog", "pog:5", true, false, false);
    message.react(":pog:", "pog:5", true, false, false);
    assert_eq!(message.reactions.len(), 1);

    // This account's reaction counts once, however often the gateway
    // says it was added or removed.
    message.react("👍", "👍", false, true, true);
    message.react("👍", "👍", false, true, true);
    assert_eq!(
        (message.reactions[0].count, message.reactions[0].me),
        (2, true)
    );
    message.react("👍", "👍", false, true, false);
    message.react("👍", "👍", false, true, false);
    assert_eq!(
        (message.reactions[0].count, message.reactions[0].me),
        (1, false)
    );
    // Others' still count each time, and live animated custom reactions keep animated.
    message.react("👍", "👍", false, false, true);
    assert_eq!(message.reactions[0].count, 2);
    message.react(":party:", "party:7", true, false, true);
    assert!(message.reactions[1].animated);

    assert!(parse(&json!({"id": "1", "type": 8, "author": {"id": "1"}})).is_none());
    let deleted =
        parse(&json!({"id": "1", "type": 19, "author": {"id": "1"}, "referenced_message": null}));
    assert_eq!(deleted.unwrap().reply, Some(Reply::Deleted));
    // Without the field, Discord didn't look the original up.
    let unknown = parse(&json!({"id": "1", "type": 19, "author": {"id": "1"},
        "message_reference": {"channel_id": "11", "message_id": "500"}}));
    assert_eq!(
        unknown.unwrap().reply,
        Some(Reply::Unknown { id: "500".into() })
    );
}

#[test]
pub(super) fn shows_what_a_forward_carries() {
    let message = parse(&json!({
        "id": "1300000000000000000",
        "channel_id": "11",
        "type": 0,
        "content": "",
        "author": {"id": "1", "username": "me"},
        "attachments": [],
        "embeds": [],
        "message_reference": {"type": 1, "channel_id": "12", "message_id": "9", "guild_id": "10"},
        "message_snapshots": [{"message": {
            "type": 0,
            "content": "look",
            "flags": 0,
            "attachments": [{"filename": "clip.mp4", "size": 99, "url": "https://cdn/clip.mp4",
                "content_type": "video/mp4", "proxy_url": "https://media/clip.mp4", "width": 640, "height": 360}],
            "embeds": [],
            "sticker_items": [{"id": "7", "name": "wave", "format_type": 1}],
        }}],
    }))
    .unwrap();
    assert!(message.forwarded && !message.editable);
    assert_eq!(
        message.forward_origin,
        Some(ForwardOrigin {
            guild_id: Some("10".into()),
            channel_id: "12".into(),
            message_id: "9".into(),
            timestamp: snowflake_ms("9") / 1000,
        })
    );
    assert_eq!(message.content, "look");
    assert_eq!(
        message.attachments[0].video_url.as_deref(),
        Some("https://cdn/clip.mp4")
    );
    assert_eq!(message.attachments[1].shown, Shown::Sticker);

    // A forward from a DM has no guild_id.
    let dm_forward = parse(&json!({
        "id": "1300000000000000001",
        "channel_id": "11",
        "type": 0,
        "content": "",
        "author": {"id": "1", "username": "me"},
        "message_reference": {"type": 1, "channel_id": "55", "message_id": "1300000000000000000"},
        "message_snapshots": [{"message": {"type": 0, "content": "from dm"}}],
    }))
    .unwrap();
    assert_eq!(
        dm_forward.forward_origin,
        Some(ForwardOrigin {
            guild_id: None,
            channel_id: "55".into(),
            message_id: "1300000000000000000".into(),
            timestamp: snowflake_ms("1300000000000000000") / 1000,
        })
    );

    // A reply's reference has the default type, so it shows its own content.
    let reply = parse(&json!({
        "id": "1", "type": 19, "content": "mine", "author": {"id": "1"},
        "message_reference": {"type": 0, "message_id": "9"},
        "referenced_message": {"id": "9", "author": {"id": "2"}, "content": "theirs"},
    }))
    .unwrap();
    assert!(!reply.forwarded);
    assert!(reply.forward_origin.is_none());
    assert_eq!(reply.content, "mine");
}

#[test]
pub(super) fn tells_who_used_which_command_an_apps_answer_answers() {
    let answer = |kind: u64, extra: Value| {
        let mut value = json!({"id": "900", "type": kind, "channel_id": "11",
            "author": {"id": "5", "username": "app", "bot": true}, "content": "Done"});
        value
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        parse(&value).unwrap()
    };
    let alice = json!({"id": "1", "username": "alice", "global_name": "Alice"});
    // A slash command, with its subcommand.
    let slash = answer(
        20,
        json!({"interaction_metadata": {"id": "901", "type": 2,
        "name": "config set", "command_type": 1, "user": alice,
        "authorizing_integration_owners": {"0": "10"}}}),
    );
    let interaction = slash.interaction.unwrap();
    assert_eq!(
        (
            interaction.user_id.as_str(),
            interaction.user.as_str(),
            interaction.name.as_deref(),
            interaction.command_type
        ),
        ("1", "Alice", Some("config set"), Some(CHAT_INPUT))
    );
    assert!(slash.reply.is_none());
    // Only the deprecated object.
    let old = answer(
        20,
        json!({"interaction": {"id": "902", "type": 2, "name": "ping",
        "user": {"id": "1", "username": "alice"}}}),
    );
    let interaction = old.interaction.unwrap();
    assert_eq!(
        (interaction.id.as_str(), interaction.user.as_str()),
        ("902", "alice")
    );
    assert_eq!(interaction.name.as_deref(), Some("ping"));
    // A user command names the person it was used on.
    let user = answer(
        23,
        json!({"interaction_metadata": {"id": "903", "type": 2,
        "name": "High five", "command_type": 2, "user": alice,
        "target_user": {"id": "2", "username": "bob", "global_name": "Bob"}}}),
    );
    let interaction = user.interaction.unwrap();
    assert_eq!(interaction.command_type, Some(USER_COMMAND));
    assert_eq!(
        interaction.target_user,
        Some(("2".to_owned(), "Bob".to_owned()))
    );
    assert!(user.reply.is_none());
    // A message command's answer quotes the message.
    let quote = answer(
        23,
        json!({"interaction_metadata": {"id": "904", "type": 2,
        "name": "Quote", "command_type": 3, "user": alice, "target_message_id": "500"},
        "message_reference": {"message_id": "500", "channel_id": "11"},
        "referenced_message": {"id": "500", "author": {"id": "2", "username": "bob"},
            "content": "Wise words"}}),
    );
    assert_eq!(
        quote.interaction.unwrap().target_message_id.as_deref(),
        Some("500")
    );
    assert!(matches!(quote.reply, Some(Reply::Message { id, .. }) if id == "500"));
    // A button's follow-up quotes the message with the button, by id
    // when Discord doesn't send it.
    let button = |id: &str| {
        answer(
            0,
            json!({"id": id, "interaction_metadata": {"id": "905", "type": 3,
            "user": alice, "interacted_message_id": "600"}}),
        )
    };
    let follow_up = button("900");
    assert!(matches!(&follow_up.reply, Some(Reply::Unknown { id }) if id == "600"));
    assert_eq!(follow_up.interaction.unwrap().name, None);
    // The message the button updated quotes nothing.
    assert!(button("600").reply.is_none());
    // A form's answer names the command that opened the form.
    let form = answer(
        20,
        json!({"interaction_metadata": {"id": "906", "type": 5,
        "user": alice,
        "triggering_interaction_metadata": {"id": "907", "type": 2, "name": "feedback",
            "command_type": 1, "user": alice}}}),
    );
    let interaction = form.interaction.unwrap();
    assert_eq!(
        (interaction.id.as_str(), interaction.name.as_deref()),
        ("906", Some("feedback"))
    );
    // One a button opened quotes the button's message.
    let form = answer(
        0,
        json!({"interaction_metadata": {"id": "908", "type": 5,
        "user": alice,
        "triggering_interaction_metadata": {"id": "909", "type": 3, "user": alice,
            "interacted_message_id": "600"}}}),
    );
    assert_eq!(form.interaction.unwrap().name, None);
    assert!(matches!(&form.reply, Some(Reply::Unknown { id }) if id == "600"));
}

#[test]
pub(super) fn tells_an_answer_only_this_account_sees_and_one_still_to_come() {
    let answer = |flags: u64| {
        parse(&json!({
            "id": "5", "channel_id": "2", "type": 20, "content": "", "flags": flags,
            "author": {"id": "9", "username": "Status Bot", "bot": true},
            "interaction_metadata": {"id": "7", "type": 2, "user": {"id": "1"}},
        }))
        .unwrap()
    };
    let thinking = answer(EPHEMERAL | LOADING);
    assert!(thinking.ephemeral && thinking.loading);
    let answered = answer(EPHEMERAL);
    assert!(answered.ephemeral && !answered.loading);
    let public = answer(LOADING);
    assert!(!public.ephemeral && public.loading);
    let plain = answer(0);
    assert!(!plain.ephemeral && !plain.loading);
}

#[test]
pub(super) fn reads_a_voice_messages_length_and_waveform() {
    let voice = |flags: u64, recording: Value| {
        parse(&json!({
            "id": "1", "type": 0, "content": "", "author": {"id": "2"}, "flags": flags,
            "attachments": [recording],
        }))
        .unwrap()
        .voice
    };
    let recording = json!({
        "filename": "voice-message.ogg", "size": 36000, "url": "https://cdn/v.ogg",
        "content_type": "audio/ogg", "duration_secs": 5.48, "waveform": "AAh/gP8=",
    });
    assert_eq!(
        voice(1 << 13, recording.clone()),
        Some(VoiceMessage {
            duration_ms: 5480,
            waveform: [0, 8, 127, 128, 255].into(),
        })
    );
    // Without the flag, an Ogg file is a file.
    assert_eq!(voice(0, recording), None);
    // A waveform that isn't base64 shows flat; one too long is cut.
    let long = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, [9; 300]);
    let odd = voice(
        1 << 13,
        json!({"filename": "a.ogg", "url": "https://cdn/a.ogg", "waveform": "!", "duration_secs": 1}),
    )
    .unwrap();
    assert_eq!((odd.duration_ms, odd.waveform.len()), (1000, 0));
    let cut = voice(
        1 << 13,
        json!({"filename": "a.ogg", "url": "https://cdn/a.ogg", "waveform": long}),
    )
    .unwrap();
    assert_eq!((cut.duration_ms, cut.waveform.len()), (0, 256));
}

#[test]
pub(super) fn forwards_what_discord_forwards() {
    let forwardable = |extra: Value| {
        let mut value = json!({"id": "1", "type": 0, "content": "hi", "author": {"id": "1"}});
        value
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        parse(&value).unwrap().forwardable
    };
    assert!(forwardable(json!({})));
    assert!(forwardable(json!({"type": 19, "referenced_message": null})));
    // A forward, a voice message and an @silent one forward again.
    assert!(forwardable(
        json!({"flags": (1 << 14) | (1 << 13) | (1 << 12)})
    ));
    // An ephemeral one doesn't, nor a poll, nor a notice.
    assert!(!forwardable(json!({"flags": 1 << 6})));
    assert!(!forwardable(json!({"poll": {"question": {"text": "?"}}})));
    assert!(!forwardable(json!({"type": 6})));
}

#[test]
pub(super) fn reads_a_poll_and_counts_votes_on_it() {
    let mut message = parse(&json!({
        "id": "1", "type": 0, "content": "", "author": {"id": "2"},
        "poll": {
            "question": {"text": "Lunch?"},
            "answers": [
                {"answer_id": 1, "poll_media": {"text": "Pizza", "emoji": {"id": null, "name": "🍕"}}},
                {"answer_id": 2, "poll_media": {"text": "Soup", "emoji": {"id": "77", "name": ""}}},
                {"answer_id": 3, "poll_media": {"text": "Salad"}},
            ],
            "expiry": "2026-10-20T12:00:00.000000+00:00",
            "allow_multiselect": true,
            "layout_type": 1,
            "results": {"is_finalized": false, "answer_counts": [
                {"id": 1, "count": 3, "me_voted": true},
                {"id": 3, "count": 1, "me_voted": false},
            ]},
        },
    }))
    .unwrap();
    assert!(!message.editable, "a poll stays as it was sent");
    let poll = message.poll.as_ref().unwrap();
    assert_eq!(poll.question, "Lunch?");
    assert!(poll.multiselect && poll.counted && !poll.finalized);
    let expiry = iso_ms("2026-10-20T12:00:00Z").unwrap();
    assert_eq!(poll.expiry, Some(expiry));
    assert!(!poll.closed(expiry - 1));
    assert!(poll.closed(expiry));
    let answers: Vec<_> = poll
        .answers
        .iter()
        .map(|answer| {
            (
                answer.id,
                answer.text.as_str(),
                answer.emoji.clone(),
                answer.votes,
                answer.me,
            )
        })
        .collect();
    assert_eq!(
        answers,
        [
            (1, "Pizza", Some(("🍕".to_owned(), None)), 3, true),
            (
                2,
                "Soup",
                Some((":77:".to_owned(), Some("77".to_owned()))),
                0,
                false
            ),
            (3, "Salad", None, 1, false),
        ]
    );
    message.vote(2, false, true);
    message.vote(1, true, false);
    message.vote(9, false, true);
    let poll = message.poll.as_ref().unwrap();
    assert_eq!((poll.answers[0].votes, poll.answers[0].me), (2, false));
    assert_eq!(poll.answers[1].votes, 1);
}

#[test]
pub(super) fn tells_of_a_closed_poll_and_its_winner() {
    let notice = |fields: Value| {
        parse(&json!({
            "id": "5", "type": 46, "content": "", "author": {"id": "2"},
            "message_reference": {"message_id": "1"},
            "embeds": [{"type": "poll_result", "fields": fields}],
        }))
        .unwrap()
        .system
        .unwrap()
    };
    let field = |name: &str, value: &str| json!({"name": name, "value": value, "inline": false});
    assert_eq!(
        notice(json!([
            field("poll_question_text", "Lunch?"),
            field("victor_answer_votes", "3"),
            field("total_votes", "4"),
            field("victor_answer_id", "1"),
            field("victor_answer_text", "Pizza"),
            field("victor_answer_emoji_name", "🍕"),
        ])),
        "'s poll \u{201c}Lunch?\u{201d} has closed. Winning answer: 🍕 Pizza, 3 votes (75%)."
    );
    assert_eq!(
        notice(json!([
            field("poll_question_text", "Lunch?"),
            field("total_votes", "0")
        ])),
        "'s poll \u{201c}Lunch?\u{201d} has closed. There was no winner."
    );
}

#[test]
fn an_update_keeps_the_votes_this_account_gave() {
    let poll = |me: bool| {
        Poll::of(&json!({
            "question": {"text": "Which one?"},
            "answers": [
                {"answer_id": 1, "poll_media": {"text": "First"}},
                {"answer_id": 2, "poll_media": {"text": "Second"}},
            ],
            "results": {"is_finalized": !me, "answer_counts": [
                {"id": 1, "count": 1, "me_voted": me},
            ]},
        }))
        .expect("a poll")
    };
    let mut closed = poll(false);
    closed.keep_votes(&poll(true));
    assert!(closed.finalized);
    assert_eq!(
        closed
            .answers
            .iter()
            .map(|answer| answer.me)
            .collect::<Vec<_>>(),
        [true, false]
    );
}
