use serde_json::json;

use super::*;
use crate::ready;

#[test]
fn notifies_by_level_mute_and_mention() {
    let ready = json!({
        "guilds": [
            {"id": "10", "properties": {"name": "All", "default_message_notifications": 0}},
            {"id": "20", "properties": {"name": "Big", "default_message_notifications": 1}},
        ],
        "user_guild_settings": {"entries": [
            {"guild_id": "10", "muted": false, "message_notifications": 3, "channel_overrides": [
                {"channel_id": "12", "muted": false, "message_notifications": 2},
                {"channel_id": "4", "muted": true, "message_notifications": 3},
            ]},
            {"guild_id": null, "channel_overrides": [{"channel_id": "50", "muted": true}]},
        ]},
    });
    let unreads = Unreads::from_ready(&ready);
    let roles = HashMap::new();
    let message = |guild: Option<&str>, channel: &str, extra: Value| {
        let mut message = json!({"id": "600", "channel_id": channel, "author": {"id": "2"}});
        if let Some(guild) = guild {
            message["guild_id"] = guild.into();
        }
        message
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        message
    };
    let notifies = |message: &Value, category: Option<&str>| {
        let place = message["channel_id"].as_str().unwrap();
        unreads.notifies(message, "1", &roles, place, category, None)
    };
    let ping = json!({"mentions": [{"id": "1"}]});
    // The server's default: every message.
    assert!(notifies(&message(Some("10"), "11", json!({})), None));
    // A channel set to nothing stays quiet, even for a mention.
    assert!(!notifies(&message(Some("10"), "12", ping.clone()), None));
    // A muted category leaves mentions only.
    assert!(!notifies(&message(Some("10"), "13", json!({})), Some("4")));
    assert!(notifies(
        &message(Some("10"), "13", ping.clone()),
        Some("4")
    ));
    // A large server defaults to mentions.
    assert!(!notifies(&message(Some("20"), "21", json!({})), None));
    assert!(notifies(&message(Some("20"), "21", ping), None));
    // DMs notify unless muted; own messages and joins never do.
    assert!(notifies(&message(None, "40", json!({})), None));
    assert!(!notifies(&message(None, "50", json!({})), None));
    assert!(!notifies(
        &message(None, "40", json!({"author": {"id": "1"}})),
        None
    ));
    assert!(!notifies(
        &message(Some("10"), "11", json!({"type": 7})),
        None
    ));
    // An app's answer to a slash command or a context menu command
    // notifies as a message does: here, when it mentions this account.
    for kind in [20, 23] {
        let answer = json!({"type": kind, "author": {"id": "3", "bot": true},
            "mentions": [{"id": "1"}]});
        assert!(notifies(&message(Some("20"), "21", answer), None));
        let quiet = json!({"type": kind, "author": {"id": "3", "bot": true}});
        assert!(!notifies(&message(Some("20"), "21", quiet), None));
    }
}

#[test]
fn tracks_unreads_mentions_and_mutes() {
    let ready = json!({
        "guilds": [{"id": "10", "properties": {"name": "Test"}, "channels": [
            {"id": "4", "type": 4, "position": 0},
            {"id": "11", "type": 0, "last_message_id": "500"},
            {"id": "12", "type": 0, "last_message_id": "500"},
            {"id": "13", "type": 0, "last_message_id": "50"},
            {"id": "14", "type": 0, "last_message_id": "900", "parent_id": "4"},
        ]}],
        "read_state": {"entries": [
            {"id": "11", "last_message_id": "500", "mention_count": 0},
            {"id": "12", "last_message_id": "400", "mention_count": 0},
        ], "partial": false, "version": 1},
        "user_guild_settings": {"entries": [
            {"guild_id": "10", "muted": false, "suppress_everyone": true,
             "channel_overrides": [{"channel_id": "4", "muted": true, "mute_config": null}]},
        ]},
    });
    let mut unreads = Unreads::from_ready(&ready);
    unreads.learn_own_member("10", &json!({"joined_at": "2015-01-01T00:00:00+00:00"}));
    let mut server = ready::servers(&ready).remove(0);
    let state = |unreads: &Unreads, server: &mut ready::Server| {
        server
            .text_channels
            .iter()
            .map(|channel| {
                let (_, unread, mentions) =
                    unreads.channel(&server.id, channel, ready::Access::Join);
                (unread, mentions)
            })
            .collect::<Vec<_>>()
    };
    // 13 was never read but has messages since joining; 14 is in a muted category.
    assert_eq!(
        state(&unreads, &mut server),
        [(false, 0), (true, 0), (true, 0), (false, 0)]
    );

    let roles = HashMap::from([("10".to_owned(), vec!["30".to_owned()])]);
    let message = |id: &str, extra: Value| {
        let mut message =
            json!({"id": id, "channel_id": "11", "guild_id": "10", "author": {"id": "2"}});
        message
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        message
    };
    assert!(unreads.apply(
        &Event::MessageCreate,
        &message("600", json!({})),
        "1",
        &roles
    ));
    assert!(unreads.apply(
        &Event::MessageCreate,
        &message("601", json!({"mentions": [{"id": "1"}]})),
        "1",
        &roles
    ));
    unreads.apply(
        &Event::MessageCreate,
        &message("602", json!({"mention_roles": ["30"]})),
        "1",
        &roles,
    );
    unreads.apply(
        &Event::MessageCreate,
        &message("603", json!({"mention_everyone": true})),
        "1",
        &roles,
    );
    assert_eq!(
        state(&unreads, &mut server)[0],
        (true, 2),
        "@everyone is suppressed"
    );
    assert!(
        !unreads.apply(
            &Event::MessageCreate,
            &message("604", json!({})),
            "1",
            &roles
        ),
        "already unread"
    );

    // Where each channel was read up to, for the "New" divider: never
    // read counts from joining.
    let read = |unreads: &Unreads, server: &ready::Server| {
        server
            .text_channels
            .iter()
            .map(|channel| unreads.last_read(&server.id, &channel.id))
            .collect::<Vec<_>>()
    };
    let joined = snowflake_at(iso_ms("2015-01-01T00:00:00+00:00").unwrap());
    assert_eq!(read(&unreads, &server), [500, 400, joined, joined]);

    assert_eq!(unreads.mark_read("10", "11").as_deref(), Some("604"));
    assert_eq!(unreads.mark_read("10", "11"), None);
    assert_eq!(state(&unreads, &mut server)[0], (false, 0));
    assert_eq!(read(&unreads, &server)[0], 604);
    // Mark Unread sets the read message before the one it's on.
    unreads.mark_unread("11", 601, 1);
    assert_eq!(state(&unreads, &mut server)[0], (true, 1));
    assert_eq!(read(&unreads, &server)[0], 601);
    unreads.mark_read("10", "11");

    unreads.apply(
        &Event::MessageAck,
        &json!({"channel_id": "12", "message_id": "500"}),
        "1",
        &roles,
    );
    unreads.apply(
        &Event::MessageCreate,
        &json!({"id": "700", "channel_id": "13", "guild_id": "10", "author": {"id": "1"}}),
        "1",
        &roles,
    );
    assert_eq!(state(&unreads, &mut server)[1..3], [(false, 0), (false, 0)]);
}

#[test]
fn partial_ready_preserves_cached_reads_settings_and_channel_heads() {
    let full = json!({
        "guilds": [{
            "id": "10",
            "channels": [
                {"id": "11", "type": 0, "last_message_id": "500"},
                {"id": "12", "type": 0, "last_message_id": "600"},
            ],
            "properties": {"default_message_notifications": 1},
        }],
        "read_state": {
            "version": 5,
            "partial": false,
            "entries": [
                {"id": "11", "last_message_id": "500", "mention_count": 0},
                {"id": "12", "last_message_id": "400", "mention_count": 2},
            ],
        },
        "user_guild_settings": {
            "version": 2,
            "partial": false,
            "entries": [
                {"guild_id": "10", "muted": true, "message_notifications": 2},
            ],
        },
    });
    let first = Unreads::from_ready(&full);
    assert_eq!(first.highest_last_message_id(), 600);
    let saved = first.save();

    // Partial READY omits channel 11's read state and guild 10's settings,
    // updates channel 12's read state, and adds channel 13.
    let partial = json!({
        "guilds": [{
            "id": "10",
            "data_mode": "partial",
            "partial_updates": {
                "channels": [{"id": "13", "type": 0, "last_message_id": "700"}],
            },
            "channel_updates": [{"id": "11", "last_message_id": "800"}],
        }],
        "read_state": {
            "version": 6,
            "partial": true,
            "entries": [
                {"id": "12", "last_message_id": "600", "mention_count": 0},
            ],
        },
        "user_guild_settings": {
            "version": 2,
            "partial": true,
            "entries": [],
        },
    });
    let merged = Unreads::from_ready_with_cache(&partial, Some(&saved));
    assert_eq!(merged.highest_last_message_id(), 800);
    assert_eq!(merged.last_messages["11"], 800, "a new message while away");
    assert_eq!(merged.last_read("10", "11"), 500, "kept from cache");
    assert_eq!(merged.last_read("10", "12"), 600, "updated by partial");
    assert!(merged.settings["10"].mute.muted, "kept from cache");
}

#[test]
fn per_guild_generation_isolates_unchanged_servers() {
    let ready = json!({
        "guilds": [
            {"id": "10", "channels": [{"id": "11", "type": 0, "last_message_id": "100"}], "threads": [{"id": "12", "type": 11, "last_message_id": "105"}]},
            {"id": "20", "channels": [{"id": "21", "type": 0, "last_message_id": "200"}]},
        ],
        "private_channels": [{"id": "31", "type": 1, "last_message_id": "300"}],
    });
    let mut unreads = Unreads::from_ready(&ready);
    let roles = HashMap::new();
    let g10 = unreads.guild_generation("10");
    let g20 = unreads.guild_generation("20");

    // Message in guild 10 bumps only guild 10.
    unreads.apply(
        &Event::MessageCreate,
        &json!({"id": "110", "channel_id": "11", "guild_id": "10", "author": {"id": "2"}}),
        "1",
        &roles,
    );
    assert_ne!(unreads.guild_generation("10"), g10);
    assert_eq!(unreads.guild_generation("20"), g20);

    // Ack on a thread in guild 10 bumps only guild 10.
    let g10 = unreads.guild_generation("10");
    unreads.apply(
        &Event::MessageAck,
        &json!({"channel_id": "12", "message_id": "105"}),
        "1",
        &roles,
    );
    assert_ne!(unreads.guild_generation("10"), g10);
    assert_eq!(unreads.guild_generation("20"), g20);

    // DM message and DM ack bump neither guild 10 nor guild 20.
    let g10 = unreads.guild_generation("10");
    unreads.apply(
        &Event::MessageCreate,
        &json!({"id": "310", "channel_id": "31", "author": {"id": "2"}}),
        "1",
        &roles,
    );
    unreads.apply(
        &Event::MessageAck,
        &json!({"channel_id": "31", "message_id": "310"}),
        "1",
        &roles,
    );
    assert_eq!(unreads.guild_generation("10"), g10);
    assert_eq!(unreads.guild_generation("20"), g20);

    // Settings update for guild 20 bumps only guild 20.
    unreads.apply(
        &Event::UserGuildSettingsUpdate,
        &json!({"guild_id": "20", "muted": true}),
        "1",
        &roles,
    );
    assert_eq!(unreads.guild_generation("10"), g10);
    assert_ne!(unreads.guild_generation("20"), g20);

    // Ack on an unknown channel bumps global_gen, invalidating all guilds.
    let g10 = unreads.guild_generation("10");
    let g20 = unreads.guild_generation("20");
    unreads.apply(
        &Event::MessageAck,
        &json!({"channel_id": "999", "message_id": "500"}),
        "1",
        &roles,
    );
    assert_ne!(unreads.guild_generation("10"), g10);
    assert_ne!(unreads.guild_generation("20"), g20);
}
