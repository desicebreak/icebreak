use super::*;

#[test]
pub(super) fn falls_back_to_default_avatars() {
    assert_eq!(
        avatar("1", Some("abc")),
        "https://cdn.discordapp.com/avatars/1/abc.png?size=128"
    );
    // (1400000000000000200 >> 22) % 6 == 2
    assert_eq!(
        avatar("1400000000000000200", None),
        "https://cdn.discordapp.com/embed/avatars/2.png"
    );
}

#[test]
pub(super) fn prefers_display_names() {
    assert_eq!(
        display_name(&json!({"username": "ann", "global_name": "Ann"})),
        Some("Ann")
    );
    assert_eq!(
        display_name(&json!({"username": "ann", "global_name": null})),
        Some("ann")
    );
}

#[test]
pub(super) fn a_thread_goes_quiet_its_archive_duration_after_its_last_activity() {
    let at = |ms: u64| crate::message::snowflake_at(ms).to_string();
    let day = 86_400_000;
    let start = 1_760_000_000_000;
    let thread = parse_thread(&json!({
        "id": at(start), "type": 11, "name": "Plans", "parent_id": "11",
        "thread_metadata": {"archived": false, "auto_archive_duration": 1440,
            "archive_timestamp": "2025-10-09T08:53:20+00:00"},
    }))
    .unwrap();
    let details = thread.thread.as_deref().unwrap();
    assert_eq!(
        (details.archive_after, details.archive_changed),
        (1440, start)
    );
    // A day after it started, or after its newest message.
    assert_eq!(details.quiet_at(&thread.id), start + day);
    let mut later = details.clone();
    later.last_message = at(start + 2 * day).parse().unwrap();
    assert_eq!(later.quiet_at(&thread.id), start + 3 * day);
    // Opened again after its newest message, a day after that.
    later.archive_changed = start + 4 * day;
    assert_eq!(later.quiet_at(&thread.id), start + 5 * day);
    // Without a duration, never.
    later.archive_after = 0;
    assert_eq!(later.quiet_at(&thread.id), u64::MAX);
}

#[test]
pub(super) fn a_group_dm_knows_who_made_it_and_a_dm_has_no_maker() {
    let group = private_channel(&json!({
        "id": "5", "type": 3, "owner_id": "2", "recipient_ids": ["2", "3"],
    }))
    .unwrap();
    assert_eq!(group.owner.as_deref(), Some("2"));
    let dm = private_channel(&json!({
        "id": "6", "type": 1, "owner_id": "2", "recipient_ids": ["2"],
    }))
    .unwrap();
    assert_eq!(dm.owner, None);
}

#[test]
pub(super) fn a_group_dm_sorts_recipients_deterministically_by_snowflake() {
    let from_ids = private_channel(&json!({
        "id": "5", "type": 3, "icon": "", "recipient_ids": ["10", "2", "3", "2"],
    }))
    .unwrap();
    assert_eq!(from_ids.recipients, ["2", "3", "10"]);
    assert_eq!(from_ids.icon, None);

    let from_users = private_channel(&json!({
        "id": "5",
        "type": 3,
        "recipients": [{"id": "30"}, {"id": "5"}, {"id": "12"}],
    }))
    .unwrap();
    assert_eq!(from_users.recipients, ["5", "12", "30"]);
}

#[test]
pub(super) fn client_state_and_partial_ready_guilds_merge_onto_cached_servers() {
    let initial_ready = json!({
        "api_code_version": 1,
        "read_state": {"version": 7, "partial": false, "entries": []},
        "user_guild_settings": {"version": 3, "partial": false, "entries": []},
        "guilds": [{
            "id": "10",
            "version": 42,
            "data_mode": "full",
            "properties": {"name": "Alpha", "premium_tier": 1, "features": []},
            "member_count": 5,
            "channels": [
                {"id": "11", "name": "general", "type": 0, "position": 0},
                {"id": "12", "name": "old", "type": 0, "position": 1},
            ],
            "roles": [
                {"id": "10", "name": "@everyone", "permissions": "1024", "position": 0},
                {"id": "20", "name": "Mods", "permissions": "8", "position": 1},
            ],
            "emojis": [
                {"id": "100", "name": "old_emoji", "animated": false},
                {"id": "101", "name": "keep_emoji", "animated": true},
            ],
            "stickers": [
                {"id": "200", "name": "Old", "format_type": 1, "tags": "x"},
            ],
        }],
    });
    let full = servers(&initial_ready);
    let full_arcs: Vec<Arc<Server>> = full.into_iter().map(Arc::new).collect();
    let state = ClientState::from_ready(&initial_ready, &ClientState::default(), 999, &full_arcs);
    assert_eq!(state.guild_versions.get("10"), Some(&42));
    assert_eq!(state.read_state_version, 7);
    assert_eq!(state.user_guild_settings_version, 3);
    assert_eq!(state.highest_last_message_id, 999);
    assert_eq!(state.api_code_version, 1);

    let identify = state.identify_json();
    assert_eq!(identify["guild_versions"]["10"], 42);
    assert_eq!(identify["highest_last_message_id"], "999");
    assert_eq!(identify["read_state_version"], 7);
    assert_eq!(identify["user_guild_settings_version"], 3);
    assert_eq!(identify["user_settings_version"], -1);
    assert_eq!(identify["private_channels_version"], "0");
    assert_eq!(identify["api_code_version"], 1);
    assert_eq!(
        ClientState::default().identify_json(),
        json!({"guild_versions": {}})
    );

    let cached = vec![crate::marked::MarkedServer {
        server: full_arcs[0].clone(),
        ..Default::default()
    }];
    let partial_ready = json!({
        "guilds": [{
            "id": "10",
            "version": 43,
            "data_mode": "partial",
            "member_count": 6,
            "premium_subscription_count": 3,
            "partial_updates": {
                "deleted_channel_ids": ["12"],
                "channels": [{"id": "13", "name": "new-room", "type": 0, "position": 1}],
                "deleted_role_ids": ["20"],
                "roles": [{"id": "21", "name": "Helpers", "permissions": "0", "position": 2}],
                "deleted_emoji_ids": ["100"],
                "emojis": [{"id": "102", "name": "wave", "animated": false}],
                "deleted_sticker_ids": ["200"],
                "stickers": [{"id": "201", "name": "Hi", "format_type": 1, "tags": "hi"}],
            },
        }],
    });
    let merged = servers_with_cache(&partial_ready, &cached);
    assert_eq!(merged.len(), 1);
    let s = &merged[0];
    assert_eq!(s.name, "Alpha");
    assert_eq!(s.member_count, Some(6));
    let ch_names: Vec<&str> = s.text_channels.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(ch_names, ["general", "new-room"]);
    assert!(!s.roles.contains_key("20"));
    assert!(s.roles.contains_key("21"));
    let emoji_names: Vec<&str> = s.emojis.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(emoji_names, ["keep_emoji", "wave"]);
    let sticker_names: Vec<&str> = s.stickers.iter().map(|st| st.name.as_str()).collect();
    assert_eq!(sticker_names, ["Hi"]);
    assert_eq!(s.boosts, 3, "beside properties, which didn't come");

    // Discord couldn't say what was deleted: the next READY asks for
    // the server in full.
    let merged_arcs: Vec<Arc<Server>> = merged.into_iter().map(Arc::new).collect();
    let unsynced = json!({"guilds": [{
        "id": "10",
        "version": 44,
        "data_mode": "partial",
        "unable_to_sync_deletes": true,
    }]});
    let state = ClientState::from_ready(&unsynced, &state, 999, &merged_arcs);
    assert!(state.guild_versions.is_empty());
}
