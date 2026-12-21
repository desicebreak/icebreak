use super::*;

#[test]
pub(super) fn channel_permissions_follow_roles_and_overwrites() {
    let everyone = VIEW_CHANNEL | CONNECT;
    let server = Server {
        id: "10".into(),
        owner_id: Some("99".into()),
        roles: HashMap::from([
            ("10".into(), everyone),
            ("20".into(), 0),
            ("30".into(), ADMINISTRATOR),
        ])
        .into(),
        ..Default::default()
    };
    let open = Channel::default();
    // Hidden from @everyone, shown to role 20.
    let staff = Channel {
        overwrites: vec![
            Overwrite {
                id: "10".into(),
                member: false,
                allow: 0,
                deny: VIEW_CHANNEL,
            },
            Overwrite {
                id: "20".into(),
                member: false,
                allow: VIEW_CHANNEL,
                deny: 0,
            },
        ]
        .into(),
        ..Default::default()
    };
    // Visible, but one member may not connect.
    let banned = Channel {
        overwrites: vec![Overwrite {
            id: "1".into(),
            member: true,
            allow: 0,
            deny: CONNECT,
        }]
        .into(),
        ..Default::default()
    };
    assert_eq!(server.access(&open, "1", &[]), Access::Join);
    assert_eq!(server.access(&staff, "1", &[]), Access::Hidden);
    assert_eq!(server.access(&staff, "1", &["20".into()]), Access::Join);
    assert_eq!(server.access(&banned, "1", &[]), Access::Locked);
    assert_eq!(server.access(&banned, "2", &[]), Access::Join);
    assert_eq!(
        server.access(&staff, "99", &[]),
        Access::Join,
        "the owner sees everything"
    );
    assert_eq!(
        server.access(&staff, "1", &["30".into()]),
        Access::Join,
        "administrators too"
    );
}

#[test]
pub(super) fn hidden_channels_come_as_no_access() {
    // As Discord sends a voice channel this account may not view, and
    // a category, with the OBFUSCATED flag and their names hidden.
    let mut server = server(&json!({
        "id": "10", "properties": {"name": "Test"},
        "roles": [{"id": "10", "permissions": (VIEW_CHANNEL | CONNECT).to_string()}],
        "channels": [
            {"id": "11", "type": 2, "name": "___hidden___", "topic": "___hidden___",
             "flags": 1 << 17, "position": 0, "parent_id": "12", "permission_overwrites": []},
            {"id": "12", "type": 4, "name": "___hidden___", "flags": 1 << 17, "position": 0},
            {"id": "13", "type": 2, "name": "Lounge", "flags": 0, "position": 1},
        ],
    }))
    .unwrap();
    let hidden = server.channel("11").unwrap();
    assert_eq!(
        (hidden.name.as_str(), hidden.topic.as_deref()),
        ("No Access", None)
    );
    assert!(hidden.obfuscated);
    assert_eq!(server.categories["12"].name, "No Access");
    assert_eq!(
        server.access(hidden, "1", &[]),
        Access::Hidden,
        "hidden though no overwrite says so"
    );
    assert_eq!(
        server.access(server.channel("13").unwrap(), "1", &[]),
        Access::Join
    );
    // Shown again, it comes with its name.
    server.put_channel(
        &json!({"id": "11", "type": 2, "name": "Staff", "flags": 0, "guild_id": "10"}),
    );
    let shown = server.channel("11").unwrap();
    assert_eq!((shown.name.as_str(), shown.obfuscated), ("Staff", false));
    assert_eq!(server.access(shown, "1", &[]), Access::Join);
}

#[test]
pub(super) fn paused_invites_come_from_features_and_incidents() {
    let paused = server(&json!({
        "id": "10",
        "properties": {
            "name": "Test",
            "incidents_data": {"invites_disabled_until": "2030-01-01T00:00:00+00:00"},
        },
    }))
    .unwrap();
    let until = 1_893_456_000;
    assert_eq!(paused.invites_paused_until, Some(until));
    assert_eq!(paused.invites_paused(until - 1), Some(until));
    assert_eq!(paused.invites_paused(until), None, "resumed");
    let disabled = server(&json!({
        "id": "10", "properties": {"name": "Test", "features": ["INVITES_DISABLED"]},
    }))
    .unwrap();
    assert_eq!(disabled.invites_paused(until), Some(u64::MAX), "no end");
    let open = server(&json!({"id": "10", "properties": {"name": "Test"}})).unwrap();
    assert_eq!(open.invites_paused(0), None);
}

#[test]
pub(super) fn slowmode_and_forwarding_follow_permissions_and_features() {
    use permission::{MANAGE_MESSAGES, READ_MESSAGE_HISTORY};
    let mut server = server(&json!({
        "id": "10", "properties": {"name": "Test", "features": ["FORWARDING_DISABLED"]},
    }))
    .unwrap();
    assert!(server.forwarding_disabled);
    server.forwarding_disabled = false;
    server.roles = HashMap::from([
        ("10".into(), VIEW_CHANNEL | READ_MESSAGE_HISTORY),
        ("20".into(), MANAGE_MESSAGES),
    ])
    .into();
    let slow = parse_channel(&json!({"id": "11", "type": 0, "rate_limit_per_user": 30})).unwrap();
    assert_eq!(slow.slowmode, 30);
    assert!(server.slowed(&slow, "1", &[]));
    assert!(
        !server.slowed(&slow, "1", &["20".into()]),
        "moderators bypass it"
    );
    assert!(server.forwards_from(&slow, "1", &[]));
    let unread = Channel {
        overwrites: vec![Overwrite {
            id: "10".into(),
            member: false,
            allow: 0,
            deny: READ_MESSAGE_HISTORY,
        }]
        .into(),
        ..Default::default()
    };
    assert!(!server.forwards_from(&unread, "1", &[]));
}

#[test]
pub(super) fn a_timeout_leaves_its_member_viewing_and_reading() {
    use permission::{MANAGE_MESSAGES, READ_MESSAGE_HISTORY, SEND_MESSAGES};
    let mut server = Server {
        id: "10".into(),
        owner_id: Some("99".into()),
        roles: HashMap::from([
            (
                "10".into(),
                VIEW_CHANNEL | READ_MESSAGE_HISTORY | SEND_MESSAGES,
            ),
            ("20".into(), MANAGE_MESSAGES | permission::KICK_MEMBERS),
            ("30".into(), ADMINISTRATOR),
        ])
        .into(),
        my_timeout: Some(Timeout {
            user: "1".into(),
            until: u64::MAX,
        }),
        ..Default::default()
    };
    // Even a member's own overwrite doesn't give back what it takes.
    let general = Channel {
        overwrites: vec![Overwrite {
            id: "1".into(),
            member: true,
            allow: SEND_MESSAGES,
            deny: 0,
        }]
        .into(),
        ..Default::default()
    };
    let mods = ["20".to_owned()];
    assert_eq!(
        server.channel_permissions(&general, "1", &mods),
        VIEW_CHANNEL | READ_MESSAGE_HISTORY
    );
    assert_eq!(
        server.server_permissions("1", &mods),
        VIEW_CHANNEL | READ_MESSAGE_HISTORY
    );
    assert!(!server.may_send(&general, "1", &mods));
    assert_eq!(server.deletes(&general, "1", &mods), Deletes::Own);
    assert!(
        server.may_send(&general, "2", &mods),
        "only the one timed out"
    );
    assert_eq!(
        server.server_permissions("1", &["30".into()]),
        permission::ALL,
        "nor administrators"
    );
    server.my_timeout.as_mut().unwrap().user = "99".into();
    assert!(server.may_send(&general, "99", &[]), "nor the owner");
}

#[test]
pub(super) fn may_attach_follows_attach_files_and_overwrites() {
    use permission::{ATTACH_FILES, SEND_MESSAGES, VIEW_CHANNEL};
    let parent = Channel {
        id: "20".into(),
        overwrites: vec![Overwrite {
            id: "10".into(),
            member: false,
            allow: 0,
            deny: ATTACH_FILES,
        }]
        .into(),
        ..Default::default()
    };
    let allowed = Channel {
        id: "21".into(),
        ..Default::default()
    };
    let thread = Channel {
        id: "30".into(),
        parent: Some("20".into()),
        thread: Some(Box::new(Thread::default())),
        ..Default::default()
    };
    let server = Server {
        id: "10".into(),
        owner_id: Some("99".into()),
        roles: HashMap::from([("10".to_owned(), VIEW_CHANNEL | SEND_MESSAGES | ATTACH_FILES)])
            .into(),
        text_channels: vec![parent.clone(), allowed.clone()],
        ..Default::default()
    };
    assert!(server.may_attach(&allowed, "1", &[]));
    assert!(!server.may_attach(&parent, "1", &[]));
    assert!(
        !server.may_attach(&thread, "1", &[]),
        "a thread inherits its parent channel's overwrites"
    );
    assert!(server.may_attach(&parent, "99", &[]), "owner may attach");
}

#[test]
pub(super) fn deletes_follow_manage_messages_and_archived_threads() {
    use permission::{MANAGE_MESSAGES, SEND_MESSAGES};
    let mut server = Server {
        id: "10".into(),
        ..Default::default()
    };
    let general = Channel::default();
    assert_eq!(
        server.deletes(&general, "1", &["20".into()]),
        Deletes::Own,
        "without the roles"
    );
    server.roles = HashMap::from([
        (
            "10".into(),
            VIEW_CHANNEL | SEND_MESSAGES | SEND_MESSAGES_IN_THREADS,
        ),
        ("20".into(), MANAGE_MESSAGES),
    ])
    .into();
    assert_eq!(server.deletes(&general, "1", &[]), Deletes::Own);
    assert_eq!(server.deletes(&general, "1", &["20".into()]), Deletes::Any);
    let thread = |archived, locked| Channel {
        thread: Some(Box::new(Thread {
            archived,
            locked,
            ..Default::default()
        })),
        ..Default::default()
    };
    assert_eq!(
        server.deletes(&thread(false, true), "1", &["20".into()]),
        Deletes::Any,
        "an open thread, even locked"
    );
    assert_eq!(server.deletes(&thread(true, false), "1", &[]), Deletes::Own);
    assert_eq!(
        server.deletes(&thread(true, true), "1", &["20".into()]),
        Deletes::None
    );
    let quiet = Channel {
        overwrites: vec![Overwrite {
            id: "10".into(),
            member: false,
            allow: 0,
            deny: SEND_MESSAGES_IN_THREADS,
        }]
        .into(),
        ..thread(true, false)
    };
    assert_eq!(
        server.deletes(&quiet, "1", &["20".into()]),
        Deletes::None,
        "one it may not open again"
    );
    let message = |author: &str, invoker: Option<&str>| crate::message::Message {
        author_id: author.into(),
        invoker: invoker.map(str::to_owned),
        ..Default::default()
    };
    assert!(Deletes::Own.allow(&message("1", None), "1"));
    assert!(!Deletes::Own.allow(&message("2", None), "1"));
    assert!(
        Deletes::Own.allow(&message("2", Some("1")), "1"),
        "an app's answer to its command"
    );
    assert!(!Deletes::Own.allow(&message("2", Some("3")), "1"));
    assert!(Deletes::Any.allow(&message("2", None), "1"));
    assert!(!Deletes::None.allow(&message("1", None), "1"));
    let call = crate::message::Message {
        undeletable: true,
        ..message("1", None)
    };
    assert!(!Deletes::Any.allow(&call, "1"));
}

#[test]
pub(super) fn placing_channels_moves_them_and_says_where_they_were() {
    let mut server = server(&json!({
        "id": "10",
        "channels": [
            {"id": "4", "type": 4, "name": "Talk", "position": 0},
            {"id": "5", "type": 4, "name": "Games", "position": 1},
            {"id": "11", "type": 0, "name": "general", "position": 0, "parent_id": "4"},
            {"id": "12", "type": 0, "name": "news", "position": 1, "parent_id": "4"},
        ],
    }))
    .unwrap();
    let placement = |id: &str, position, parent: Option<Option<&str>>| Placement {
        id: id.into(),
        position,
        parent: parent.map(|parent| parent.map(str::to_owned)),
    };
    let was = server.place(&[
        placement("12", 0, Some(Some("5"))),
        placement("11", 1, None),
        placement("5", 0, None),
        placement("4", 1, None),
    ]);
    assert_eq!(
        was,
        [
            placement("12", 1, Some(Some("4"))),
            placement("11", 0, None),
            placement("5", 1, None),
            placement("4", 0, None),
        ]
    );
    let order: Vec<_> = server
        .text_channels
        .iter()
        .map(|channel| (channel.id.as_str(), channel.parent.as_deref()))
        .collect();
    assert_eq!(
        order,
        [("12", Some("5")), ("11", Some("4"))],
        "Games comes first"
    );
    server.place(&was);
    assert_eq!(server.text_channels[0].id, "11");
}

#[test]
pub(super) fn categories_keep_their_overwrites() {
    let mut server = server(&json!({
        "id": "10",
        "roles": [{"id": "10", "permissions": VIEW_CHANNEL.to_string()},
                  {"id": "20", "permissions": "0"}],
        "channels": [{"id": "4", "type": 4, "name": "Staff", "position": 0,
                      "permission_overwrites": [
                          {"id": "10", "type": 0, "allow": "0", "deny": VIEW_CHANNEL.to_string()},
                          {"id": "20", "type": 0, "allow": VIEW_CHANNEL.to_string(), "deny": "0"},
                      ]}],
    }))
    .unwrap();
    let sees = |server: &Server, roles: &[String]| {
        server
            .category_permissions("4", "1", roles)
            .map(|held| held & VIEW_CHANNEL != 0)
    };
    assert_eq!(sees(&server, &[]), Some(false));
    assert_eq!(sees(&server, &["20".into()]), Some(true));
    assert_eq!(server.category_permissions("5", "1", &[]), None);
    // CHANNEL_UPDATE opens it to everyone.
    server.put_channel(&json!({"id": "4", "type": 4, "name": "Staff", "position": 0}));
    assert_eq!(sees(&server, &[]), Some(true));
}

#[test]
pub(super) fn server_permissions_and_the_role_hierarchy() {
    use permission::*;
    let mut server = server(&json!({
        "id": "10", "owner_id": "99",
        "properties": {"name": "Test", "default_message_notifications": 0},
        "roles": [
            {"id": "10", "name": "@everyone", "permissions": "1024", "position": 0},
            {"id": "20", "name": "Mods", "permissions": (KICK_MEMBERS | MANAGE_ROLES).to_string(), "position": 3},
            {"id": "30", "name": "Helpers", "permissions": "0", "position": 2},
            {"id": "40", "name": "Admins", "permissions": ADMINISTRATOR.to_string(), "position": 5},
            {"id": "50", "name": "Bot", "permissions": "0", "position": 1, "managed": true},
        ],
    }))
    .unwrap();
    assert_eq!(server.default_level, Level::All);
    let mods = ["20".to_owned()];
    let helpers = ["30".to_owned()];
    let admins = ["40".to_owned()];
    let may =
        |user: &str, roles: &[String], bit: u64| server.server_permissions(user, roles) & bit != 0;
    assert!(may("1", &mods, KICK_MEMBERS));
    assert!(!may("1", &mods, BAN_MEMBERS));
    assert!(!may("1", &[], KICK_MEMBERS));
    assert!(may("1", &[], VIEW_CHANNEL), "from @everyone");
    assert!(
        may("1", &admins, MODERATE_MEMBERS),
        "administrators may all"
    );
    assert!(may("99", &[], MANAGE_GUILD), "so may the owner");

    // A member acts on those below their highest role, never the owner
    // or themselves; the owner acts on everyone else.
    assert!(server.outranks("1", &mods, "2", &helpers));
    assert!(!server.outranks("2", &helpers, "1", &mods));
    assert!(!server.outranks("1", &mods, "3", &mods), "an equal");
    assert!(!server.outranks("1", &admins, "99", &[]));
    assert!(server.outranks("99", &[], "1", &admins));
    assert!(!server.outranks("1", &admins, "1", &admins));

    // Roles below one's highest, with Manage Roles, but not @everyone
    // or a managed one.
    assert!(server.may_grant("1", &mods, "30"));
    assert!(!server.may_grant("1", &mods, "20"), "not their own level");
    assert!(!server.may_grant("1", &mods, "40"));
    assert!(!server.may_grant("1", &mods, "50"), "managed");
    assert!(!server.may_grant("1", &mods, "10"), "@everyone");
    assert!(!server.may_grant("2", &helpers, "50"));
    assert!(!server.may_grant("2", &helpers, "10"));
    assert!(!server.may_grant("2", &["30".to_owned()], "10"));
    assert!(server.may_grant("99", &[], "40"), "the owner grants any");
    assert!(!server.may_grant("99", &[], "77"), "not one it lacks");
    assert!(server.may_grant("1", &admins, "20"));

    server.remove_role("50");
    assert!(server.managed_roles.is_empty());
}
