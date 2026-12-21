use super::*;

#[test]
pub(super) fn lists_dms_newest_first_with_unreads() {
    let ready = json!({
        "user": {"id": "1", "username": "me"},
        "users": [
            {"id": "2", "username": "ann", "global_name": "Ann", "avatar": "abc"},
            {"id": "3", "username": "bob"},
        ],
        "private_channels": [
            {"id": "20", "type": 1, "recipient_ids": ["2"], "last_message_id": "500"},
            {"id": "21", "type": 3, "recipient_ids": ["2", "3"], "last_message_id": "600"},
            {"id": "22", "type": 3, "name": "Plans", "icon": "def", "recipient_ids": ["3"]},
            {"id": "23", "type": 1, "recipient_ids": ["3"], "is_message_request": true},
        ],
        "read_state": {"entries": [{"id": "21", "last_message_id": "550", "mention_count": 1}]},
    });
    let mut tracker = Tracker::from_ready("1".into(), &ready, Default::default());
    let listed = |tracker: &mut Tracker| -> Vec<(String, bool, u64)> {
        tracker
            .snapshot()
            .conversations
            .into_iter()
            .filter(|dm| !dm.request)
            .map(|dm| (dm.name.clone(), dm.unread, dm.mentions))
            .collect()
    };
    assert_eq!(
        listed(&mut tracker),
        [
            ("Ann, bob".into(), true, 1),
            ("Ann".into(), false, 0),
            ("Plans".into(), false, 0),
        ],
        "a DM without a read state is read"
    );
    let snapshot = tracker.snapshot();
    let dm = |id: &str| {
        snapshot
            .conversations
            .iter()
            .find(|dm| dm.id == id)
            .unwrap()
    };
    let ann = dm("20");
    assert!(!ann.group && ann.people == 2);
    assert!(
        ann.avatar
            .as_deref()
            .unwrap()
            .ends_with("/avatars/2/abc.png?size=128")
    );
    assert!(
        dm("22")
            .avatar
            .as_deref()
            .unwrap()
            .contains("/channel-icons/22/def.png")
    );
    assert_eq!(dm("21").avatar, None);

    // Ann writes: her DM comes first, and each message counts.
    let message = |id: &str| json!({"id": id, "channel_id": "20", "author": {"id": "2"}});
    assert!(tracker.apply(&Event::MessageCreate, &message("700")));
    tracker.apply(&Event::MessageCreate, &message("701"));
    assert_eq!(listed(&mut tracker)[0], ("Ann".into(), true, 2));
    assert_eq!(
        tracker.unreads.mark_read(PRIVATE, "20").as_deref(),
        Some("701")
    );
    assert_eq!(listed(&mut tracker)[0], ("Ann".into(), false, 0));

    // A muted DM shows nothing.
    tracker.apply(
        &Event::UserGuildSettingsUpdate,
        &json!({"guild_id": null, "channel_overrides": [{"channel_id": "20", "muted": true}]}),
    );
    tracker.apply(&Event::MessageCreate, &message("702"));
    assert_eq!(listed(&mut tracker)[0], ("Ann".into(), false, 0));

    // DMs open, close and change their people.
    tracker.apply(
        &Event::ChannelCreate,
        &json!({"id": "800", "type": 1, "recipients": [{"id": "4", "username": "cat"}]}),
    );
    assert_eq!(listed(&mut tracker)[0].0, "cat");
    tracker.apply(&Event::ChannelDelete, &json!({"id": "800", "type": 1}));
    tracker.apply(
        &Event::ChannelRecipientAdd,
        &json!({"channel_id": "22", "user": {"id": "4", "username": "cat"}}),
    );
    tracker.apply(
        &Event::ChannelRecipientRemove,
        &json!({"channel_id": "22", "user": {"id": "3"}}),
    );
    tracker.apply(
        &Event::PresenceUpdate,
        &json!({"user": {"id": "4"}, "status": "idle", "activities": []}),
    );
    let members: Vec<_> = tracker
        .group_members("22")
        .unwrap()
        .into_iter()
        .map(|member| (member.name, member.group, member.presence))
        .collect();
    assert_eq!(
        members,
        [
            ("cat".into(), "Members — 2".into(), Presence::Idle),
            // MemberLists gives this account its own presence.
            ("me".into(), "Members — 2".into(), Presence::Offline),
        ]
    );
    assert!(
        tracker.group_members("20").is_none(),
        "a DM lists no members"
    );
    assert_eq!(
        tracker.snapshot().conversations.len(),
        4,
        "with the request"
    );
}

#[test]
pub(super) fn message_requests_wait_to_be_answered() {
    let ready = json!({
        "user": {"id": "1", "username": "me"},
        "users": [{"id": "2", "username": "ann"}, {"id": "3", "username": "spam"}],
        "private_channels": [
            {"id": "20", "type": 1, "recipient_ids": ["2"], "is_message_request": true},
            {"id": "21", "type": 1, "recipient_ids": ["3"], "is_message_request": true, "is_spam": true},
        ],
    });
    let mut tracker = Tracker::from_ready("1".into(), &ready, Default::default());
    for (id, channel, author) in [("500", "20", "2"), ("501", "21", "3")] {
        tracker.apply(
            &Event::MessageCreate,
            &json!({"id": id, "channel_id": channel, "author": {"id": author}}),
        );
    }
    let listed: Vec<_> = tracker
        .snapshot()
        .conversations
        .into_iter()
        .map(|dm| (dm.name.clone(), dm.request, dm.spam, dm.unread, dm.mentions))
        .collect();
    assert_eq!(
        listed,
        [
            ("spam".into(), true, true, false, 0),
            ("ann".into(), true, false, true, 0)
        ],
        "requests count no mentions, and spam isn't unread"
    );

    // Each request is asked for its message once, and shows the newest
    // it knows; a deleted one is asked for again.
    let mut wanted = tracker.previews_wanted();
    wanted.sort();
    assert_eq!(wanted, ["20", "21"]);
    assert!(tracker.previews_wanted().is_empty());
    let message = |id: &str, content: &str| {
        icebreak_discord_proto::message::parse(&json!({
            "id": id, "channel_id": "20", "content": content,
            "author": {"id": "2", "username": "ann"},
        }))
        .unwrap()
    };
    assert!(tracker.preview(&message("502", "Later")));
    assert!(
        tracker.put_previews(&json!([{"channel_id": "20", "message_preview": {
            "id": "503", "channel_id": "20", "content": "Latest", "author": {"id": "2"},
        }}]))
    );
    assert!(
        !tracker.preview(&message("500", "Hello")),
        "an older message stays out"
    );
    let previewed = |tracker: &mut Tracker| {
        let snapshot = tracker.snapshot();
        let dm = snapshot
            .conversations
            .iter()
            .find(|dm| dm.id == "20")
            .unwrap();
        dm.preview.as_ref().map(|preview| preview.text.clone())
    };
    assert_eq!(previewed(&mut tracker).as_deref(), Some("Latest"));
    assert!(tracker.unpreview("20", "503"));
    assert_eq!(previewed(&mut tracker), None);
    assert_eq!(tracker.previews_wanted(), ["20"]);
    assert!(tracker.preview(&message("504", "Again")));

    // Accepting makes it a DM; ignoring removes it.
    tracker.apply(
        &Event::ChannelUpdate,
        &json!({"id": "20", "type": 1, "recipient_ids": ["2"], "is_message_request": false}),
    );
    tracker.apply(&Event::ChannelDelete, &json!({"id": "21", "type": 1}));
    let snapshot = tracker.snapshot();
    assert_eq!(snapshot.conversations.len(), 1);
    assert!(!snapshot.conversations[0].request);
    assert_eq!(snapshot.conversations[0].mentions, 1);
    assert_eq!(
        snapshot.conversations[0].preview, None,
        "a DM shows no request's message"
    );
    assert!(tracker.previews_wanted().is_empty());
    assert!(!tracker.preview(&message("505", "Hi")));
}

#[test]
pub(super) fn marks_voice_channels_this_account_can_join() {
    let hidden = r#"[{"id": "10", "type": 0, "allow": "0", "deny": "1024"},
                         {"id": "20", "type": 0, "allow": "1024", "deny": "0"}]"#;
    let ready = json!({
        "user": {"id": "1"},
        "guilds": [{"id": "10", "properties": {"name": "Test", "owner_id": "9"},
            "roles": [{"id": "10", "permissions": "1049600"}, {"id": "20", "permissions": "0"}],
            "channels": [
                {"id": "11", "name": "Lounge", "type": 2, "position": 0},
                {"id": "12", "name": "Staff", "type": 2, "position": 1,
                 "permission_overwrites": serde_json::from_str::<Value>(hidden).unwrap()},
            ]}],
        "merged_members": [[{"user_id": "1", "roles": []}]],
    });
    let mut tracker = Tracker::from_ready("1".into(), &ready, Default::default());
    let channels = |tracker: &mut Tracker| -> Vec<String> {
        tracker.snapshot().servers[0]
            .voice_channels()
            .filter(|channel| channel.marks.access == ready::Access::Join)
            .map(|channel| channel.name.clone())
            .collect()
    };
    assert_eq!(channels(&mut tracker), ["Lounge"]);
    tracker.apply(
        &Event::GuildMemberUpdate,
        &json!({"guild_id": "10", "user": {"id": "1"}, "roles": ["20"]}),
    );
    assert_eq!(channels(&mut tracker), ["Lounge", "Staff"]);
}

#[test]
pub(super) fn a_timeout_leaves_this_account_reading_until_it_ends() {
    let now = now_ms() / 1000 * 1000;
    let iso = |ms: u64| {
        chrono::DateTime::from_timestamp_millis(ms as i64)
            .unwrap()
            .to_rfc3339()
    };
    let until = now + 3_600_000;
    let ready = json!({
        "user": {"id": "1"},
        "guilds": [{"id": "10", "properties": {"name": "Test", "owner_id": "9"},
            // Viewing, sending and connecting.
            "roles": [{"id": "10", "permissions": "1051648"}],
            "channels": [
                {"id": "11", "name": "general", "type": 0, "position": 0},
                {"id": "12", "name": "Lounge", "type": 2, "position": 1},
            ]}],
        "merged_members": [[{"user_id": "1", "roles": [],
            "communication_disabled_until": iso(until)}]],
    });
    let mut tracker = Tracker::from_ready("1".into(), &ready, Default::default());
    let snapshot = tracker.snapshot();
    let server = &snapshot.servers[0];
    assert_eq!(
        server.my_timeout,
        Some(ready::Timeout {
            user: "1".into(),
            until
        })
    );
    let access = |server: &MarkedServer| {
        server
            .text_channels()
            .chain(server.voice_channels())
            .map(|channel| channel.marks.access)
            .collect::<Vec<_>>()
    };
    assert_eq!(access(server), [ready::Access::Locked; 2]);
    // The copy that carries the timeout is kept while it lasts.
    assert_eq!(&tracker.snapshot().servers[0], server);
    assert!(Arc::ptr_eq(
        &server.server,
        &tracker.snapshot().servers[0].server
    ));
    assert_eq!(tracker.next_quiet(now), Some(until), "published again then");

    // Once it ends, what it took comes back.
    tracker.apply(
        &Event::GuildMemberUpdate,
        &json!({"guild_id": "10", "user": {"id": "1"}, "roles": [],
            "communication_disabled_until": iso(now - 1000)}),
    );
    let snapshot = tracker.snapshot();
    let server = &snapshot.servers[0];
    assert_eq!(server.my_timeout, None);
    assert_eq!(access(server), [ready::Access::Join; 2]);
    assert_eq!(tracker.next_quiet(now), None);
}

#[test]
pub(super) fn restoring_threads_keeps_numeric_order_without_duplicates() {
    let ready = json!({
        "user": {"id": "1"},
        "guilds": [{"id": "10", "properties": {"name": "Test", "owner_id": "1"},
            "threads": [{"id":"9","type":11},{"id":"100","type":11},{"id":"20","type":11}]}]
    });
    let mut tracker = Tracker::from_ready("1".into(), &ready, Default::default());
    let earlier = tracker.snapshot();
    tracker.server_mut("10").unwrap().threads = Arc::default();
    for id in ["9", "100", "20", "20"] {
        tracker.keep_thread(&earlier.servers, "10", id);
    }
    let threads = &tracker.servers[0].threads;
    assert_eq!(
        threads.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
        ["100", "20", "9"]
    );
}

#[test]
pub(super) fn keeps_what_a_list_of_threads_shows_of_each() {
    let ready = json!({
        "user": {"id": "1"},
        "guilds": [{"id": "10", "properties": {"name": "Test", "owner_id": "9"},
            "roles": [{"id": "10", "permissions": "0"}],
            "channels": [{"id": "11", "name": "general", "type": 0, "position": 0}],
            "threads": []}],
        "merged_members": [[{"user_id": "1", "roles": []}]],
    });
    let mut tracker = Tracker::from_ready("1".into(), &ready, Default::default());
    // Subscribing syncs the server's active threads with their newest
    // messages, whose authors' names are learnt.
    let sync = json!({"guild_id": "10",
        "threads": [{"id": "300", "type": 11, "name": "Book club", "parent_id": "11",
            "guild_id": "10", "last_message_id": "350", "member_count": 2,
            "member_ids_preview": ["2", "3"],
            "thread_metadata": {"archived": false, "locked": false}}],
        "members": [],
        "most_recent_messages": [{"id": "350", "channel_id": "300", "type": 0,
            "content": "Chapter 3 by Friday?",
            "author": {"id": "2", "username": "bob", "global_name": "Bob"}}]});
    assert!(tracker.apply(&Event::ThreadListSync, &sync));
    let details = |tracker: &mut Tracker| {
        tracker.snapshot().servers[0].threads[0]
            .thread
            .as_deref()
            .unwrap()
            .clone()
    };
    let known = details(&mut tracker);
    assert_eq!((known.last_message, known.members), (350, 2));
    assert_eq!(known.member_preview, ["2", "3"]);
    let recent = known.recent.unwrap();
    assert_eq!(
        (recent.author.as_str(), recent.content.as_str()),
        ("2", "Chapter 3 by Friday?")
    );
    assert_eq!(tracker.names.read().unwrap().user_name("2"), Some("Bob"));

    // A later message is its newest; someone else joining changes its count.
    let message = json!({"id": "360", "channel_id": "300", "guild_id": "10", "type": 0,
        "content": "Yes", "author": {"id": "3", "username": "carol"}});
    assert!(tracker.apply(&Event::MessageCreate, &message));
    let joined = json!({"id": "300", "guild_id": "10", "member_count": 3,
        "added_members": [{"user_id": "4"}], "removed_member_ids": []});
    assert!(tracker.apply(&Event::ThreadMembersUpdate, &joined));
    assert!(
        !tracker.apply(&Event::ThreadMembersUpdate, &joined),
        "nothing changed"
    );
    let known = details(&mut tracker);
    assert_eq!((known.last_message, known.members), (360, 3));
    assert!(!known.joined);
    assert_eq!(known.recent.unwrap().content, "Yes");
    // An update without its newest message keeps it.
    let update = json!({"id": "300", "type": 11, "name": "Book club!", "parent_id": "11",
        "guild_id": "10", "last_message_id": "350",
        "thread_metadata": {"archived": false, "locked": false}});
    assert!(tracker.apply(&Event::ThreadUpdate, &update));
    let known = details(&mut tracker);
    assert_eq!(known.last_message, 360);
    assert_eq!(known.member_preview, ["2", "3"]);
}

#[test]
pub(super) fn a_thread_goes_quiet_after_its_archive_duration_without_activity() {
    use icebreak_discord_proto::message::snowflake_at;
    let now = now_ms() / 1000 * 1000;
    let hour = 3_600_000;
    let iso = |ms: u64| {
        chrono::DateTime::from_timestamp_millis(ms as i64)
            .unwrap()
            .to_rfc3339()
    };
    let thread = |id: u64, last: u64, opened: u64| {
        json!({"id": id.to_string(), "type": 11, "name": "Plans", "parent_id": "11",
            "guild_id": "10", "last_message_id": last.to_string(),
            "thread_metadata": {"archived": false, "locked": false,
                "auto_archive_duration": 1440, "archive_timestamp": iso(opened)},
            "member": {"join_timestamp": iso(opened), "flags": 0}})
    };
    let ready = json!({
        "user": {"id": "1"},
        "guilds": [{"id": "10", "properties": {"name": "Test", "owner_id": "1"},
            "channels": [{"id": "11", "name": "general", "type": 0, "position": 0}],
            "threads": [
                // Its last message was two days ago.
                thread(snowflake_at(now - 72 * hour), snowflake_at(now - 48 * hour), now - 72 * hour),
                // Opened again an hour ago, a day after its last message.
                thread(snowflake_at(now - 96 * hour), snowflake_at(now - 25 * hour), now - hour),
            ]}],
        "merged_members": [[{"user_id": "1", "roles": []}]],
    });
    let mut tracker = Tracker::from_ready("1".into(), &ready, Default::default());
    let quiet = |tracker: &mut Tracker| -> Vec<bool> {
        tracker.snapshot().servers[0]
            .threads()
            .map(|thread| thread.marks.quiet)
            .collect()
    };
    assert_eq!(quiet(&mut tracker), [true, false]);
    // The one opened again goes quiet a day after.
    assert_eq!(tracker.next_quiet(now), Some(now + 23 * hour));

    // A message wakes the quiet one for another day.
    let id = snowflake_at(now - 72 * hour).to_string();
    let message = snowflake_at(now).to_string();
    tracker.apply(
        &Event::MessageCreate,
        &json!({"id": message, "channel_id": id, "guild_id": "10", "author": {"id": "2"}}),
    );
    assert_eq!(quiet(&mut tracker), [false, false]);
    assert_eq!(tracker.next_quiet(now), Some(now + 23 * hour));
}

#[test]
pub(super) fn a_media_channel_lists_as_a_forum() {
    let ready = json!({
        "user": {"id": "1"},
        "guilds": [{"id": "10", "properties": {"name": "Test", "owner_id": "1"},
            "channels": [{"id": "16", "name": "mods", "type": 16, "position": 0}]}],
        "merged_members": [[{"user_id": "1", "roles": []}]],
    });
    let tracker = Tracker::from_ready("1".into(), &ready, Default::default());
    let channels = &tracker.servers[0].text_channels;
    assert_eq!(channels.len(), 1);
    assert!(channels[0].forum.is_some());
}
