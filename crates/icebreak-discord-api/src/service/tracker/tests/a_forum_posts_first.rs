use super::*;

#[test]
pub(super) fn a_forum_posts_first_message_isnt_a_reply() {
    let ready = json!({
        "user": {"id": "1"},
        "guilds": [{"id": "10", "properties": {"name": "Test", "owner_id": "1"},
            "channels": [{"id": "15", "name": "ideas", "type": 15, "position": 0}]}],
        "merged_members": [[{"user_id": "1", "roles": []}]],
    });
    let mut tracker = Tracker::from_ready("1".into(), &ready, Default::default());
    let post = json!({"id": "600", "type": 11, "name": "Idea", "parent_id": "15",
        "guild_id": "10", "owner_id": "2", "message_count": 0,
        "thread_metadata": {"archived": false, "locked": false}});
    assert!(tracker.apply(&Event::ThreadCreate, &post));
    let message = |id: &str| {
        json!({"id": id, "type": 0, "channel_id": "600", "guild_id": "10",
               "author": {"id": "2"}, "content": "An idea"})
    };
    let counted = |tracker: &Tracker| {
        let details = tracker.servers[0].threads[0].thread.as_deref().unwrap();
        (details.messages, details.last_message)
    };
    // Its first message has its id: the newest, but not a reply.
    tracker.apply(&Event::MessageCreate, &message("600"));
    assert_eq!(counted(&tracker), (0, 600));
    tracker.apply(&Event::MessageCreate, &message("601"));
    assert_eq!(counted(&tracker), (1, 601));
    tracker.apply(&Event::MessageDelete, &message("600"));
    assert_eq!(counted(&tracker).0, 1);
}

#[test]
pub(super) fn follows_threads_this_account_is_in_and_views() {
    let may = (ready::permission::VIEW_CHANNEL
        | ready::permission::SEND_MESSAGES
        | ready::permission::SEND_MESSAGES_IN_THREADS)
        .to_string();
    let ready = json!({
        "user": {"id": "1"},
        "guilds": [{"id": "10", "properties": {"name": "Test", "owner_id": "9"},
            "roles": [{"id": "10", "permissions": may}],
            "channels": [{"id": "11", "name": "general", "type": 0, "position": 0}],
            "threads": [{"id": "300", "type": 11, "name": "Plans", "parent_id": "11",
                "guild_id": "10", "last_message_id": "350", "message_count": 2,
                "thread_metadata": {"archived": false, "locked": false},
                "member": {"join_timestamp": "2026-01-01T00:00:00+00:00", "flags": 0}}]}],
        "merged_members": [[{"user_id": "1", "roles": []}]],
    });
    let mut tracker = Tracker::from_ready("1".into(), &ready, Default::default());
    let threads = |tracker: &mut Tracker| -> Vec<(String, bool, ready::Access, bool, u64)> {
        tracker.snapshot().servers[0]
            .threads()
            .map(|thread| {
                let details = thread.thread.as_deref().unwrap();
                (
                    thread.id.clone(),
                    details.joined,
                    thread.marks.access,
                    thread.marks.unread,
                    details.messages,
                )
            })
            .collect()
    };
    use ready::Access::{Hidden, Join, Locked};
    // Read up to when it joined.
    assert_eq!(
        threads(&mut tracker),
        [("300".into(), true, Join, false, 2)]
    );

    // Someone else's thread is known, the newest first, without this
    // account in it; its messages count, but not its first.
    let made = json!({"id": "400", "type": 11, "name": "Later", "parent_id": "11",
        "guild_id": "10", "owner_id": "2", "thread_metadata": {"archived": false, "locked": false}});
    assert!(tracker.apply(&Event::ThreadCreate, &made));
    let message = |channel: &str, id: &str, kind: u64| {
        json!({"id": id, "type": kind, "channel_id": channel, "guild_id": "10",
               "author": {"id": "2"}, "content": "hi"})
    };
    tracker.apply(
        &Event::MessageCreate,
        &message("400", "1500000000000000000", 21),
    );
    tracker.apply(
        &Event::MessageCreate,
        &message("400", "1500000000000000001", 0),
    );
    tracker.apply(
        &Event::MessageCreate,
        &message("300", "1500000000000000002", 0),
    );
    assert_eq!(
        threads(&mut tracker),
        [
            ("400".into(), false, Join, true, 1),
            ("300".into(), true, Join, true, 3),
        ]
    );

    // Joining and leaving it, as Discord tells this account.
    let members = |added: Value, removed: Value| {
        json!({"id": "400", "guild_id": "10", "member_count": 2,
               "added_members": added, "removed_member_ids": removed})
    };
    tracker.apply(
        &Event::ThreadMembersUpdate,
        &members(
            json!([{"user_id": "1", "flags": 0, "muted": true}]),
            json!([]),
        ),
    );
    let joined = tracker.servers[0].threads[0].thread.clone().unwrap();
    assert!(joined.joined && joined.mute.muted);
    // An update without the member keeps it.
    let locked = json!({"id": "400", "type": 11, "name": "Later", "parent_id": "11",
        "guild_id": "10", "thread_metadata": {"archived": false, "locked": true}});
    tracker.apply(&Event::ThreadUpdate, &locked);
    assert_eq!(
        threads(&mut tracker)[0],
        ("400".into(), true, Locked, false, 1)
    );
    tracker.apply(
        &Event::ThreadMembersUpdate,
        &members(json!([]), json!(["1"])),
    );
    assert!(
        !tracker.servers[0].threads[0]
            .thread
            .as_ref()
            .unwrap()
            .joined
    );

    // A private thread it isn't in stays hidden.
    let private = json!({"id": "500", "type": 12, "name": "Secret", "parent_id": "11",
        "guild_id": "10", "thread_metadata": {"archived": false, "locked": false}});
    tracker.put_thread("10", &private);
    assert_eq!(threads(&mut tracker)[0].2, Hidden);

    // Viewing a thread lists it, so what lists changes.
    assert!(tracker.view("10", Some("400")));
    assert_eq!(tracker.snapshot().viewing, ["400"]);
    assert_eq!(tracker.listed_channel("10", "400".into()), "11");
    assert!(tracker.view("10", Some("11")));
    assert!(!tracker.view("10", Some("11")));
    // Or beside it.
    assert!(tracker.beside(Some("400")));
    assert_eq!(tracker.snapshot().viewing, ["11", "400"]);
    assert!(tracker.beside(None));

    // Its channel takes its threads along when deleted.
    tracker.apply(
        &Event::ChannelDelete,
        &json!({"id": "11", "guild_id": "10", "type": 0}),
    );
    assert!(threads(&mut tracker).is_empty());
}

#[test]
pub(super) fn snapshots_share_the_servers_that_stay_the_same() {
    let ready = json!({
        "user": {"id": "1"},
        "guilds": [
            {"id": "10", "properties": {"name": "One"}, "joined_at": "2026-01-02T00:00:00+00:00",
             "channels": [{"id": "11", "name": "general", "type": 0, "position": 0}]},
            {"id": "20", "properties": {"name": "Two"}, "joined_at": "2026-01-01T00:00:00+00:00",
             "channels": [{"id": "21", "name": "general", "type": 0, "position": 0}]},
        ],
    });
    let mut tracker = Tracker::from_ready("1".into(), &ready, Default::default());
    let shared = |one: &MarkedServer, other: &MarkedServer| {
        (
            Arc::ptr_eq(&one.server, &other.server),
            Arc::ptr_eq(&one.marks, &other.marks),
        )
    };
    let first = tracker.snapshot();
    let same = tracker.snapshot();
    assert_eq!(shared(&first.servers[0], &same.servers[0]), (true, true));
    assert_eq!(shared(&first.servers[1], &same.servers[1]), (true, true));

    // A message marks one server's channel unread: only its marks are
    // new, and the other server's stay shared.
    tracker.apply(
        &Event::MessageCreate,
        &json!({"id": "900", "channel_id": "21", "guild_id": "20", "author": {"id": "2"}}),
    );
    let unread = tracker.snapshot();
    assert_eq!(shared(&first.servers[0], &unread.servers[0]), (true, true));
    assert_eq!(shared(&first.servers[1], &unread.servers[1]), (true, false));
    let general = |server: &MarkedServer| server.text_channels().next().unwrap().marks.unread;
    assert!(general(&unread.servers[1]));
    assert!(!general(&first.servers[1]), "published ones don't change");

    // Changing a server copies it rather than the one a snapshot holds.
    tracker.apply(&Event::GuildUpdate, &json!({"id": "10", "name": "Renamed"}));
    let renamed = tracker.snapshot();
    assert_eq!(renamed.servers[0].name, "Renamed");
    assert_eq!(unread.servers[0].name, "One");
    assert_eq!(
        shared(&unread.servers[1], &renamed.servers[1]),
        (true, true)
    );
}

#[test]
pub(super) fn a_dm_follows_what_its_person_equips() {
    let ready = json!({
        "user": {"id": "1"},
        "users": [{"id": "2", "username": "ann"}],
        "private_channels": [{"id": "20", "type": 1, "recipient_ids": ["2"]}],
    });
    let mut tracker = Tracker::from_ready("1".into(), &ready, Default::default());
    let dm = |tracker: &mut Tracker| tracker.snapshot().conversations[0].clone();
    assert_eq!(dm(&mut tracker).decoration, None);
    tracker.names.write().unwrap().learn_user(&json!({
        "id": "2", "username": "ann",
        "avatar_decoration_data": {"asset": "a", "sku_id": "77"},
        "collectibles": {"nameplate": {"sku_id": "88", "palette": "sky"}},
        "display_name_styles": {"font_id": 3, "effect_id": 1, "colors": [1]},
    }));
    let equipped = dm(&mut tracker);
    assert!(
        equipped
            .decoration
            .as_deref()
            .is_some_and(|url| url.contains("/collectibles-shop/77/"))
    );
    let plate = equipped.nameplate.as_ref().unwrap();
    assert!(plate.picture.contains("/collectibles-shop/88/"));
    assert_eq!(equipped.style.map(|style| style.font), Some(3));
}

#[test]
pub(super) fn snapshots_share_the_dms_and_lists_that_stay_the_same() {
    let ready = json!({
        "user": {"id": "1"},
        "users": [{"id": "2", "username": "ann"}, {"id": "3", "username": "bob"}],
        "relationships": [{"id": "2", "type": 1}, {"id": "3", "type": 1}],
        "private_channels": [
            {"id": "20", "type": 1, "recipient_ids": ["2"]},
            {"id": "30", "type": 1, "recipient_ids": ["3"]},
        ],
    });
    let mut tracker = Tracker::from_ready("1".into(), &ready, Default::default());
    let dm = |snapshot: &Snapshot, id: &str| {
        let found = snapshot.conversations.iter().find(|dm| dm.id == id);
        found.unwrap().clone()
    };
    let first = tracker.snapshot();
    let same = tracker.snapshot();
    assert!(Arc::ptr_eq(&dm(&first, "20"), &dm(&same, "20")));
    assert!(Arc::ptr_eq(&dm(&first, "30"), &dm(&same, "30")));
    assert!(Arc::ptr_eq(&first.friends, &same.friends));
    assert!(Arc::ptr_eq(&first.friend_list, &same.friend_list));
    assert!(Arc::ptr_eq(&first.friend_requests, &same.friend_requests));

    // Bob going idle changes his DM and the friends list, nothing else.
    tracker.apply(
        &Event::PresenceUpdate,
        &json!({"user": {"id": "3"}, "status": "idle", "activities": []}),
    );
    let idle = tracker.snapshot();
    assert_eq!(dm(&idle, "30").presence, Some(Presence::Idle));
    assert!(!Arc::ptr_eq(&dm(&first, "30"), &dm(&idle, "30")));
    assert!(!Arc::ptr_eq(&first.friend_list, &idle.friend_list));
    assert!(Arc::ptr_eq(&dm(&first, "20"), &dm(&idle, "20")));
    assert!(Arc::ptr_eq(&first.friends, &idle.friends));

    // A message from Ann marks her DM unread, and only hers.
    tracker.apply(
        &Event::MessageCreate,
        &json!({"id": "900", "channel_id": "20", "author": {"id": "2"}}),
    );
    let unread = tracker.snapshot();
    assert!(dm(&unread, "20").unread);
    assert!(!dm(&idle, "20").unread, "published ones don't change");
    assert!(Arc::ptr_eq(&dm(&idle, "30"), &dm(&unread, "30")));
    assert!(Arc::ptr_eq(&idle.friend_list, &unread.friend_list));

    // A DM closed is forgotten.
    tracker.apply(
        &Event::ChannelDelete,
        &json!({"id": "30", "type": 1, "recipient_ids": ["3"]}),
    );
    assert_eq!(tracker.snapshot().conversations.len(), 1);
    assert_eq!(tracker.kept.conversations.len(), 1);
}

#[test]
pub(super) fn a_voice_channels_chat_is_unread_as_a_text_channel_is() {
    let ready = json!({
        "user": {"id": "1"},
        "guilds": [{"id": "10", "properties": {"name": "One"},
            "channels": [{"id": "11", "name": "Lounge", "type": 2, "position": 0,
                          "last_message_id": "800"}]}],
        "read_state": {"entries": [{"id": "11", "last_message_id": "700", "mention_count": 1}]},
    });
    let mut tracker = Tracker::from_ready("1".into(), &ready, Default::default());
    let marks = |tracker: &mut Tracker| {
        let snapshot = tracker.snapshot();
        let voice = snapshot.servers[0].voice_channels().next().unwrap().marks;
        (voice.unread, voice.mentions, voice.last_read)
    };
    assert_eq!(marks(&mut tracker), (true, 1, 700));
    tracker.apply(
        &Event::MessageCreate,
        &json!({"id": "900", "channel_id": "11", "guild_id": "10",
                "author": {"id": "2"}, "mentions": [{"id": "1"}]}),
    );
    assert_eq!(marks(&mut tracker), (true, 2, 700));
    tracker.apply(
        &Event::MessageAck,
        &json!({"channel_id": "11", "message_id": "900", "mention_count": 0}),
    );
    assert_eq!(marks(&mut tracker), (false, 0, 900));
}

#[test]
pub(super) fn group_dms_pick_sorted_member_pairs_keep_custom_icons_and_track_online_presence() {
    let ready = json!({
        "user": {"id": "1", "username": "me"},
        "users": [
            {"id": "2", "username": "ann", "global_name": "Ann", "avatar": "a2"},
            {"id": "10", "username": "ten", "global_name": "Ten", "avatar": "a10"},
            {"id": "30", "username": "bob", "global_name": "Bob", "avatar": "a30"},
            {"id": "5", "username": "cy", "global_name": "Cy", "avatar": "a5"},
        ],
        "private_channels": [
            {"id": "100", "type": 3, "name": "Two", "recipient_ids": ["2"]},
            {"id": "101", "type": 3, "name": "Five", "recipient_ids": ["30", "10", "5", "2"]},
            {"id": "102", "type": 3, "name": "Custom", "icon": "customhash", "recipient_ids": ["30", "10", "5"]},
        ],
    });
    let mut tracker = Tracker::from_ready("1".into(), &ready, Default::default());
    let snap = tracker.snapshot();
    let dm = |id: &str| {
        snap.conversations
            .iter()
            .find(|dm| dm.id == id)
            .unwrap()
            .clone()
    };

    // 2-member group DM (self + 1 recipient), no custom icon.
    let two = dm("100");
    assert!(two.group && two.people == 2);
    assert_eq!(two.avatar, None);
    assert_eq!(two.group_avatars, None);
    assert_eq!(two.presence, None);

    // >2-member group DM, no custom icon -> sorted snowflake pair ["2", "5"].
    let five = dm("101");
    assert!(five.group && five.people == 5);
    assert_eq!(five.avatar, None);
    let pair = five.group_avatars.as_ref().expect("two member avatars");
    assert_eq!(pair[0].id, "2");
    assert_eq!(pair[0].name, "Ann");
    assert!(pair[0].avatar.ends_with("/avatars/2/a2.png?size=128"));
    assert_eq!(pair[1].id, "5");
    assert_eq!(pair[1].name, "Cy");
    assert!(pair[1].avatar.ends_with("/avatars/5/a5.png?size=128"));

    // Custom icon overrides fallback pair even with >2 members.
    let custom = dm("102");
    assert!(
        custom
            .avatar
            .as_deref()
            .is_some_and(|url| url.contains("/channel-icons/102/customhash.png"))
    );
    assert_eq!(custom.group_avatars, None);

    // Mobile online counts as online (green dot) for group DMs; idle/dnd do not.
    tracker.apply(
        &Event::ReadySupplemental,
        &json!({
            "lazy_private_channels": [
                {"id": "103", "type": 3, "name": "Lazy", "recipient_ids": ["30", "5", "10"]}
            ],
            "merged_presences": {"friends": [], "guilds": [[
                {"user_id": "2", "status": "online", "client_status": {"mobile": "online"}},
                {"user_id": "10", "status": "dnd"},
            ]]},
        }),
    );
    let snap = tracker.snapshot();
    let find = |id: &str| snap.conversations.iter().find(|dm| dm.id == id).unwrap();
    assert_eq!(find("100").presence, Some(Presence::Online));
    assert_eq!(find("101").presence, Some(Presence::Online));
    assert_eq!(find("102").presence, None);
    let lazy_pair = find("103").group_avatars.as_ref().unwrap();
    assert_eq!(
        [lazy_pair[0].id.as_str(), lazy_pair[1].id.as_str()],
        ["5", "10"]
    );

    // Recipient add/remove updates sorted pair and falls back to 2-member when down to 1 other.
    tracker.apply(
        &Event::ChannelRecipientAdd,
        &json!({"channel_id": "103", "user": {"id": "3", "username": "amy", "avatar": "a3"}}),
    );
    let snap = tracker.snapshot();
    let lazy_pair = snap
        .conversations
        .iter()
        .find(|dm| dm.id == "103")
        .unwrap()
        .group_avatars
        .as_ref()
        .unwrap();
    assert_eq!(
        [lazy_pair[0].id.as_str(), lazy_pair[1].id.as_str()],
        ["3", "5"]
    );

    for gone in ["3", "5", "10"] {
        tracker.apply(
            &Event::ChannelRecipientRemove,
            &json!({"channel_id": "103", "user": {"id": gone}}),
        );
    }
    let snap = tracker.snapshot();
    let lazy = snap.conversations.iter().find(|dm| dm.id == "103").unwrap();
    assert_eq!(lazy.people, 2);
    assert_eq!(lazy.group_avatars, None);

    // CHANNEL_UPDATE setting or clearing custom icon toggles group_avatars.
    tracker.apply(
        &Event::ChannelUpdate,
        &json!({"id": "101", "type": 3, "name": "Five", "icon": "newhash",
                "recipients": [{"id": "30"}, {"id": "5"}, {"id": "10"}, {"id": "2"}]}),
    );
    let snap = tracker.snapshot();
    let five = snap.conversations.iter().find(|dm| dm.id == "101").unwrap();
    assert!(five.avatar.as_deref().unwrap().contains("newhash"));
    assert_eq!(five.group_avatars, None);

    tracker.apply(
        &Event::ChannelUpdate,
        &json!({"id": "101", "type": 3, "name": "Five", "icon": null,
                "recipients": [{"id": "30"}, {"id": "5"}, {"id": "10"}, {"id": "2"}]}),
    );
    let snap = tracker.snapshot();
    let five = snap.conversations.iter().find(|dm| dm.id == "101").unwrap();
    assert_eq!(five.avatar, None);
    assert!(five.group_avatars.is_some());
}

#[test]
pub(super) fn user_update_changing_only_username_refreshes_the_snapshot() {
    let ready = json!({
        "user": {"id": "1", "username": "alice", "global_name": "Alice"},
    });
    let mut tracker = Tracker::from_ready("1".into(), &ready, Arc::default());
    assert_eq!(
        tracker.snapshot().account.as_ref().unwrap().username,
        "alice"
    );
    assert!(tracker.apply(
        &Event::UserUpdate,
        &json!({"id": "1", "username": "alice_new", "global_name": "Alice"}),
    ));
    assert_eq!(
        tracker.snapshot().account.as_ref().unwrap().username,
        "alice_new"
    );
}

#[test]
pub(super) fn group_dm_channel_update_preserves_recipients_when_owner_transfers() {
    let names = Arc::new(RwLock::new(Names::default()));
    let mut tracker = Tracker::from_ready(
        "1".into(),
        &json!({
            "user": {"id": "1", "username": "me"},
            "users": [
                {"id": "2", "username": "bob"},
                {"id": "3", "username": "cara"},
            ],
            "guilds": [],
            "private_channels": [{
                "id": "50",
                "type": 3,
                "name": "Crew",
                "owner_id": "2",
                "recipient_ids": ["2", "3"],
            }],
        }),
        names,
    );

    // Bob (user 2) transfers ownership to me (user 1). Discord broadcasts
    // CHANNEL_UPDATE from Bob's perspective: `recipients` lists me and Cara
    // and omits Bob. Bob must remain in the group's member list.
    tracker.apply(
        &Event::ChannelUpdate,
        &json!({
            "id": "50",
            "type": 3,
            "name": "Crew",
            "owner_id": "1",
            "recipients": [
                {"id": "1", "username": "me"},
                {"id": "3", "username": "cara"},
            ],
        }),
    );

    let snap = tracker.snapshot();
    let group = snap.conversations.iter().find(|dm| dm.id == "50").unwrap();
    assert_eq!(group.owner.as_deref(), Some("1"));
    assert_eq!(group.people, 3);
    let ids: Vec<_> = tracker
        .group_members("50")
        .unwrap()
        .into_iter()
        .map(|member| member.user_id)
        .collect();
    assert!(ids.contains(&"1".to_owned()));
    assert!(
        ids.contains(&"2".to_owned()),
        "former owner must stay listed"
    );
    assert!(ids.contains(&"3".to_owned()));
}
