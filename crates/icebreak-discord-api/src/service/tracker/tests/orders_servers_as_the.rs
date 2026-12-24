use super::*;

#[test]
pub(super) fn orders_servers_as_the_settings_do() {
    let guild = |id: &str, name: &str, joined: &str| json!({"id": id, "name": name, "joined_at": joined, "channels": [], "roles": []});
    let ready = json!({
        "user": {"id": "1", "username": "me"},
        "guilds": [
            guild("10", "Alpha", "2026-01-01T00:00:00+00:00"),
            guild("20", "Bravo", "2026-02-01T00:00:00+00:00"),
            guild("30", "Charlie", "2026-03-01T00:00:00+00:00"),
            guild("40", "Delta", "2026-04-01T00:00:00+00:00"),
        ],
        // Charlie on its own, then a folder of Alpha and Delta; Bravo is
        // missing, as a server joined from another client may be.
        "user_settings_proto": write_server_order(&[&[30], &[10, 40]]),
    });
    let mut tracker = Tracker::from_ready("1".into(), &ready, Default::default());
    let order = |tracker: &Tracker| -> Vec<String> {
        tracker
            .servers
            .iter()
            .map(|server| server.name.clone())
            .collect()
    };
    assert_eq!(order(&tracker), ["Bravo", "Charlie", "Alpha", "Delta"]);

    // A server just joined goes first, until the settings place it.
    tracker.apply(
        &Event::GuildCreate,
        &guild("50", "Echo", "2026-05-01T00:00:00+00:00"),
    );
    assert_eq!(
        order(&tracker),
        ["Echo", "Bravo", "Charlie", "Alpha", "Delta"]
    );
    tracker.apply(
        &Event::UserSettingsProtoUpdate,
        &json!({"settings": {"type": 1, "proto":
            write_server_order(&[&[40], &[50], &[30], &[20], &[10]])}}),
    );
    assert_eq!(
        order(&tracker),
        ["Delta", "Echo", "Charlie", "Bravo", "Alpha"]
    );

    // Changing only the status leaves the order alone.
    tracker.apply(
        &Event::UserSettingsProtoUpdate,
        &json!({"settings": {"type": 1, "proto": settings::encode_status(&settings::write_custom(&[], None, 1))}, "partial": true}),
    );
    assert_eq!(
        order(&tracker),
        ["Delta", "Echo", "Charlie", "Bravo", "Alpha"]
    );
    assert!(tracker.snapshot().folders.is_empty());

    // A folder keeps its servers together, in its order.
    let games = settings::Folder {
        id: "7".into(),
        name: Some("Games".into()),
        color: None,
        servers: vec!["40".into(), "10".into()],
    };
    tracker.apply(
        &Event::UserSettingsProtoUpdate,
        &json!({"settings": {"type": 1, "proto": settings::write_server_list(&[
            settings::Folder { servers: vec!["20".into()], ..Default::default() },
            games.clone(),
            settings::Folder { servers: vec!["30".into()], ..Default::default() },
        ]).unwrap()}}),
    );
    assert_eq!(
        order(&tracker),
        ["Echo", "Bravo", "Delta", "Alpha", "Charlie"]
    );
    assert_eq!(&*tracker.snapshot().folders, [games]);

    // Releasing a server updates the snapshot before the save completes.
    let change = tracker.file_server("50", false, "7", true, None).unwrap();
    assert_eq!(
        order(&tracker),
        ["Bravo", "Delta", "Alpha", "Echo", "Charlie"]
    );
    assert_eq!(tracker.snapshot().folders[0].servers, ["40", "10", "50"]);

    assert!(tracker.restore_server_list(change));
    assert_eq!(
        order(&tracker),
        ["Echo", "Bravo", "Delta", "Alpha", "Charlie"]
    );
    assert_eq!(tracker.snapshot().folders[0].servers, ["40", "10"]);

    // A newer server update takes precedence over a failed save.
    let change = tracker.file_server("50", false, "7", true, None).unwrap();
    tracker.apply(
        &Event::UserSettingsProtoUpdate,
        &json!({"settings": {"type": 1, "proto":
            write_server_order(&[&[10], &[20], &[30], &[40], &[50]])}}),
    );
    assert!(!tracker.restore_server_list(change));
    assert_eq!(
        order(&tracker),
        ["Alpha", "Bravo", "Charlie", "Delta", "Echo"]
    );
}

#[test]
pub(super) fn shows_the_status_the_settings_hold() {
    let away = CustomStatus {
        text: "Fixing the bridge".into(),
        emoji_name: Some("🔧".into()),
        ..Default::default()
    };
    let ready = json!({
        "user": {"id": "1", "username": "me"},
        "user_settings_proto": settings::encode_status(&settings::write_custom(&[], Some(&away), 1)),
    });
    let mut tracker = Tracker::from_ready("1".into(), &ready, Default::default());
    assert_eq!(tracker.snapshot().custom_status, Some(away));
    // Kept whole, for the next change to start from.
    assert!(tracker.snapshot().status_settings.is_some());
    assert_eq!(tracker.snapshot().presence, "online");
    assert_eq!(
        tracker.own_presence(settings::Away::default())["activities"][0]["state"],
        "Fixing the bridge"
    );

    // Settings of another type say nothing of it; clearing it does.
    let cleared = settings::encode_status(&settings::write_custom(&[], None, 1));
    assert!(!tracker.apply(
        &Event::UserSettingsProtoUpdate,
        &json!({"settings": {"type": 2, "proto": cleared}, "partial": true}),
    ));
    assert!(tracker.snapshot().custom_status.is_some());
    assert!(tracker.apply(
        &Event::UserSettingsProtoUpdate,
        &json!({"settings": {"type": 1, "proto": cleared}, "partial": true}),
    ));
    assert_eq!(tracker.snapshot().custom_status, None);
    assert_eq!(
        tracker.own_presence(settings::Away::default())["activities"],
        json!([])
    );
}

#[test]
pub(super) fn tracks_friend_requests_both_ways() {
    let ready = json!({
        "user": {"id": "1", "username": "me"},
        "relationships": [
            {"id": "2", "type": 1, "user": {"id": "2", "username": "ann"}},
            {"id": "3", "type": 3, "since": "2026-10-01T10:00:00+00:00",
                "user": {"id": "3", "username": "bob"}},
            {"id": "4", "type": 4, "since": "2026-10-02T10:00:00+00:00",
                "user": {"id": "4", "username": "cat"}},
            {"id": "5", "type": 3, "since": "2026-10-03T10:00:00+00:00",
                "is_spam_request": true, "user": {"id": "5", "username": "spam"}},
        ],
    });
    let mut tracker = Tracker::from_ready("1".into(), &ready, Default::default());
    let listed = |tracker: &mut Tracker| -> Vec<(String, bool, bool)> {
        tracker
            .snapshot()
            .friend_requests
            .iter()
            .map(|request| (request.name.clone(), request.incoming, request.spam))
            .collect()
    };
    assert_eq!(
        listed(&mut tracker),
        [
            ("spam".to_owned(), true, true),
            ("bob".to_owned(), true, false),
            ("cat".to_owned(), false, false),
        ],
        "those sent to this account first, the newest first"
    );

    // Accepting Bob's makes him a friend; Cat's is cancelled.
    tracker.apply(
        &Event::RelationshipAdd,
        &json!({"id": "3", "type": 1, "user": {"id": "3", "username": "bob"}}),
    );
    tracker.apply(&Event::RelationshipRemove, &json!({"id": "4", "type": 4}));
    tracker.apply(
        &Event::RelationshipUpdate,
        &json!({"id": "5", "nickname": "x"}),
    );
    assert_eq!(listed(&mut tracker), [("spam".to_owned(), true, true)]);
    assert_eq!(*tracker.snapshot().friends, ["2", "3"]);
    let friends: Vec<_> = tracker
        .snapshot()
        .friend_list
        .iter()
        .map(|friend| (friend.name.clone(), friend.presence))
        .collect();
    assert_eq!(
        friends,
        [("ann".to_owned(), None), ("bob".to_owned(), None)],
        "by name"
    );
    // A friend's presence changes the friends list, though there's no DM with them.
    assert!(tracker.apply(
        &Event::PresenceUpdate,
        &json!({"user": {"id": "3"}, "status": "idle", "activities": []}),
    ));
    assert_eq!(
        tracker.snapshot().friend_list[1].presence,
        Some(Presence::Idle)
    );

    // Blocking Ann ends the friendship, and her messages stop notifying.
    tracker.apply(&Event::RelationshipAdd, &json!({"id": "2", "type": 2}));
    assert_eq!(*tracker.snapshot().friends, ["3"]);
    assert_eq!(*tracker.snapshot().blocked, ["2"]);
    let blocked = &tracker.snapshot().blocked_list[0];
    assert_eq!(
        (blocked.name.as_str(), blocked.username.as_deref()),
        ("ann", None),
        "the blocked list names her, her username once"
    );
    let from = |author: &str| json!({"channel_id": "9", "author": {"id": author}, "content": "hi"});
    assert!(!tracker.notifies(&from("2")));
    tracker.apply(&Event::RelationshipRemove, &json!({"id": "2", "type": 2}));
    assert!(tracker.snapshot().blocked.is_empty());
    assert!(tracker.notifies(&from("2")));

    // Ignoring Bob populates ignored_list with his name.
    tracker.apply(
        &Event::RelationshipAdd,
        &json!({"id": "3", "type": 1, "user_ignored": true}),
    );
    assert_eq!(*tracker.snapshot().ignored, ["3"]);
    let ignored = &tracker.snapshot().ignored_list[0];
    assert_eq!(ignored.user_id, "3");
    assert_eq!(ignored.name, "bob");
    assert_eq!(ignored.username, None);
    tracker.apply(
        &Event::RelationshipUpdate,
        &json!({"id": "3", "type": 1, "user_ignored": false}),
    );
    assert!(tracker.snapshot().ignored_list.is_empty());

    // Do Not Disturb silences everyone, until the status changes.
    tracker.status = DO_NOT_DISTURB.into();
    assert!(!tracker.notifies(&from("3")));
    tracker.status = "idle".into();
    assert!(tracker.notifies(&from("3")));
}

#[test]
pub(super) fn follows_calls_and_streams_to_new_servers() {
    let ready = json!({
        "user": {"id": "1", "username": "me"},
        "guilds": [{"id": "10", "properties": {"name": "Test"}, "channels": [
            {"id": "11", "name": "Lounge", "type": 2, "position": 0},
        ]}],
    });
    let mut tracker = Tracker::from_ready("1".into(), &ready, Default::default());
    let update = json!({"guild_id": "10", "token": "new", "endpoint": "moved.discord.media:443"});
    assert!(
        tracker.moved(&Event::VoiceServerUpdate, &update).is_none(),
        "not in a call there"
    );
    tracker.apply(
        &Event::VoiceStateUpdate,
        &json!({"guild_id": "10", "user_id": "1", "channel_id": "11", "session_id": "s"}),
    );
    let Some(Live::VoiceMoved { guild, server }) =
        tracker.moved(&Event::VoiceServerUpdate, &update)
    else {
        panic!("the call moved");
    };
    assert_eq!(guild, "10");
    assert_eq!(
        (
            server.session_id.as_str(),
            server.token.as_str(),
            server.endpoint.as_str()
        ),
        ("s", "new", "moved.discord.media:443")
    );
    let allocating = json!({"guild_id": "10", "token": "new", "endpoint": null});
    assert!(
        tracker
            .moved(&Event::VoiceServerUpdate, &allocating)
            .is_none()
    );

    // A stream moves where its last STREAM_CREATE said.
    let key = stream::key("10", "11", "1");
    let server_update =
        json!({"stream_key": key, "token": "t2", "endpoint": "moved.discord.media:443"});
    assert!(
        tracker
            .moved(&Event::StreamServerUpdate, &server_update)
            .is_none(),
        "a stream it isn't in"
    );
    tracker.apply(
        &Event::StreamCreate,
        &json!({"stream_key": key, "rtc_server_id": "rtc"}),
    );
    tracker.apply(
        &Event::StreamCreate,
        &json!({"stream_key": key, "rtc_server_id": "rtc2"}),
    );
    let Some(Live::StreamMoved(server)) = tracker.moved(&Event::StreamServerUpdate, &server_update)
    else {
        panic!("the stream moved");
    };
    assert_eq!(
        (
            server.rtc_server_id.as_str(),
            server.session_id.as_str(),
            server.token.as_str()
        ),
        ("rtc2", "s", "t2")
    );
    tracker.apply(
        &Event::StreamDelete,
        &json!({"stream_key": key, "reason": "user_requested"}),
    );
    assert!(
        tracker
            .moved(&Event::StreamServerUpdate, &server_update)
            .is_none()
    );
}

#[test]
pub(super) fn a_dm_nobody_wrote_in_offers_a_wave_and_marks_discords_own_account() {
    let ready = json!({
        "user": {"id": "1", "username": "me"},
        "users": [
            {"id": "2", "username": "ann"},
            {"id": "3", "username": "discord", "system": true},
        ],
        "private_channels": [
            {"id": "20", "type": 1, "recipient_ids": ["2"]},
            {"id": "21", "type": 1, "recipient_ids": ["3"], "last_message_id": "500"},
            {"id": "22", "type": 3, "recipient_ids": ["2", "3"]},
        ],
    });
    let mut tracker = Tracker::from_ready("1".into(), &ready, Default::default());
    let snapshot = tracker.snapshot();
    let dm = |id: &str| {
        snapshot
            .conversations
            .iter()
            .find(|dm| dm.id == id)
            .unwrap()
    };
    assert!(dm("20").empty && !dm("20").official);
    assert!(!dm("21").empty && dm("21").official);
    assert!(!dm("22").empty, "a group DM is never offered a wave");
}
