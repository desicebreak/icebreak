use super::*;

#[test]
fn a_server_search_stays_open_in_its_channels_and_jumps_into_them() {
    let mut app = discord_server();
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server("discord:10".into()),
    )));
    app.dispatch(Action::SelectRoom("discord:10:11".into()));
    app.dispatch(Action::Place(PlaceAction::Search("plan".into())));
    let hit = |room: &str, item: &str| icebreak_model::chat::SearchHit {
        room: room.into(),
        message: message(item, false),
        thread: None,
    };
    app.apply(Event::Room(RoomEvent::Found {
        place: "discord:10".into(),
        query: "plan".into(),
        sort: icebreak_model::chat::SearchSort::Newest,
        offset: 0,
        result: Ok(icebreak_model::chat::Searched::Page {
            total: 2,
            hits: vec![hit("discord:10:13", "d:7"), hit("discord:10:11", "d:5")],
            words: "plan".into(),
            indexing_older: false,
        }),
    }));
    assert_eq!(app.state.search_shown().unwrap().results.len(), 2);

    // A result in #general, open, jumps there at once.
    app.apply(Event::Room(RoomEvent::Timeline {
        room: "discord:10:11".into(),
        messages: vec![message("d:5", false).into()],
    }));
    app.dispatch(Action::JumpInRoom {
        room: "discord:10:11".into(),
        item: "d:5".into(),
    });
    assert_eq!(app.state.selected.as_deref(), Some("discord:10:11"));
    assert_eq!(
        app.state.jump.as_ref().map(|(item, _)| item.as_str()),
        Some("d:5")
    );

    // One in #memes, unread since "d:3", opens it on the messages around
    // the result, the search staying.
    let effects = app.dispatch(Action::JumpInRoom {
        room: "discord:10:13".into(),
        item: "d:8".into(),
    });
    assert!(matches!(
        effects.as_slice(),
        [.., Effect::Backend(Command::Room(RoomCommand::Around { room, item }))]
            if room == "discord:10:13" && item == "d:8"
    ));
    assert!(
        app.state.search_shown().is_some(),
        "the server's search stays"
    );
    let unread_jumps = app.state.unread_jump;
    let around = |app: &mut Application, items: &[&str]| {
        app.apply(window(
            "discord:10:13",
            icebreak_protocol::chat::Direction::Around,
            false,
        ));
        let messages = items.iter().map(|item| message(item, false)).collect();
        app.apply(Event::Room(RoomEvent::Timeline {
            room: "discord:10:13".into(),
            messages: timeline(messages),
        }))
    };
    // A window that doesn't reach the last read message stays: the result
    // shows rather than the messages around "d:3".
    let effects = around(&mut app, &["d:7", "d:8", "d:9"]);
    assert!(!effects.iter().any(|effect| matches!(
        effect,
        Effect::Backend(Command::Room(RoomCommand::Around { .. }))
    )));
    assert_eq!(
        app.state.jump.as_ref().map(|(item, _)| item.as_str()),
        Some("d:8")
    );
    assert_eq!(app.state.first_unread.as_deref(), Some("d:7"));
    // One that reaches it shows the "New" divider without scrolling to it.
    app.dispatch(Action::SelectRoom("discord:10:11".into()));
    app.dispatch(Action::JumpInRoom {
        room: "discord:10:13".into(),
        item: "d:8".into(),
    });
    around(&mut app, &["d:3", "d:4", "d:8", "d:9"]);
    assert_eq!(
        app.state.jump.as_ref().map(|(item, _)| item.as_str()),
        Some("d:8")
    );
    assert_eq!(app.state.first_unread.as_deref(), Some("d:4"));
    assert_eq!(
        app.state.unread_jump, unread_jumps,
        "the \"New\" divider doesn't take the view from it"
    );

    // A voice channel can't search, so it closes the search.
    app.dispatch(Action::Open("discord:10:14".into()));
    assert!(app.state.search.is_none());
}

#[test]
fn a_discord_servers_menu_and_header_offer_its_notifications() {
    use MenuChoice::*;
    let mut app = discord_server();
    assert_eq!(
        app.menu_choices("discord:10"),
        [
            MarkRead,
            MuteServer,
            ServerNotifications,
            ServerPrivacy,
            HideMuted,
            // Her role manages roles.
            ServerSettings,
            EditServerProfile,
            LeaveServer,
            CopyLink,
            CopyId
        ]
    );
    assert_eq!(
        app.header_choices("discord:10"),
        [
            ServerBoost,
            ServerSettings,
            ServerNotifications,
            ServerPrivacy,
            EditServerProfile,
            HideMuted,
            ReportServer,
            LeaveServer,
            CopyServerInfo
        ],
        "the header's dropdown lists the menu's choices in its own order"
    );
    assert!(app.header_choices("discord:10:11").is_empty());
    assert_eq!(
        app.state.menu_choices("discord:10:11"),
        [
            AddFavorite,
            ChannelMute,
            ChannelNotifications,
            CopyLink,
            CopyId
        ]
    );
    assert_eq!(
        app.menu_choices("discord:10:11"),
        [
            AddFavorite,
            PinChannel,
            CopyLink,
            ChannelMute,
            ChannelNotifications,
            // Her role may manage its permissions.
            EditChannel,
            CopyId
        ],
        "a channel's menu is a conversation's, with pinning it, and its \
         notifications after its link"
    );

    change_marks(&mut app, |_, marks| {
        let mut settings =
            icebreak_discord_proto::notifications::Notifications::clone(&marks.notifications);
        settings.mute = icebreak_discord_proto::notifications::Mute {
            muted: true,
            until: None,
        };
        marks.notifications = Arc::new(settings);
    });
    assert_eq!(app.menu_choices("discord:10")[1], UnmuteServer);

    // Discord takes no changes while it's away, so they aren't offered.
    app.apply(discord_event(icebreak_discord_api::service::Snapshot {
        status: icebreak_discord_api::service::Status::Connecting,
        ..icebreak_discord_api::service::Snapshot::clone(
            &crate::application::discord_snapshot(&app).unwrap(),
        )
    }));
    assert_eq!(app.menu_choices("discord:10"), [MarkRead, CopyLink, CopyId]);
    assert_eq!(
        app.header_choices("discord:10"),
        [CopyServerInfo],
        "the header's dropdown keeps what there is to copy, which changes nothing"
    );
}

#[test]
fn a_discord_category_has_a_menu_that_marks_its_channels_read() {
    use MenuChoice::*;
    let mut app = discord_server();
    assert!(app.state.is_category("discord:10:4"));
    assert!(!app.state.is_category("discord:10:11"));
    assert!(!app.state.is_category("discord:10"));
    assert_eq!(
        app.category_of("discord:10:12").as_deref(),
        Some("discord:10:4")
    );
    assert_eq!(app.category_of("discord:10:4"), None);
    // #memes mentions her; the header's notification choices sit between.
    assert_eq!(
        app.menu_choices("discord:10:4"),
        [
            MarkRead,
            ChannelMute,
            ChannelNotifications,
            EditChannel,
            CopyId
        ]
    );
    assert!(matches!(
        app.dispatch(Action::MarkRead("discord:10:4".into())).as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::MarkRead { room, .. }))] if room == "discord:10:13"
    ));
    change_marks(&mut app, |server, marks| {
        for channel in &server.text_channels {
            marks.channel_mut(server, &channel.id).unwrap().mentions = 0;
        }
    });
    assert_eq!(
        app.menu_choices("discord:10:4"),
        [ChannelMute, ChannelNotifications, EditChannel, CopyId]
    );
    assert!(
        app.dispatch(Action::MarkRead("discord:10:4".into()))
            .is_empty()
    );
}

#[test]
fn discord_invites_go_to_a_channel_this_account_may_invite_to() {
    use MenuChoice::*;
    use icebreak_discord_proto::ready::permission;
    let mut app = discord_server();
    assert!(
        !app.menu_choices("discord:10").contains(&Invite),
        "nobody may"
    );
    assert!(
        app.dispatch(Action::Place(PlaceAction::OpenInvite("discord:10".into())))
            .is_empty()
    );
    change_server(&mut app, |server| {
        let bits = permission::VIEW_CHANNEL
            | permission::SEND_MESSAGES
            | permission::CREATE_INSTANT_INVITE;
        server.put_role(
            &serde_json::json!({"id": "10", "name": "@everyone", "position": 0,
                                            "permissions": bits.to_string()}),
        );
    });
    assert_eq!(app.menu_choices("discord:10")[1], Invite);
    assert_eq!(app.header_choices("discord:10")[..2], [ServerBoost, Invite]);
    assert_eq!(
        app.menu_choices("discord:10:11"),
        [
            AddFavorite,
            Invite,
            PinChannel,
            CopyLink,
            ChannelMute,
            ChannelNotifications,
            // Her role may manage its permissions.
            EditChannel,
            CopyId
        ],
        "inviting to a channel comes before pinning it and its link"
    );
    assert!(
        !app.menu_choices("discord:10:4").contains(&Invite),
        "a category"
    );

    // The server's first channel, or the open one.
    assert_eq!(
        app.invite_channel("discord:10").as_deref(),
        Some("discord:10:11")
    );
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server("discord:10".into()),
    )));
    app.dispatch(Action::SelectRoom("discord:10:12".into()));
    assert_eq!(
        app.invite_channel("discord:10").as_deref(),
        Some("discord:10:12")
    );

    let effects = app.dispatch(Action::Place(PlaceAction::OpenInvite("discord:10".into())));
    assert!(matches!(
        effects.as_slice(),
        [Effect::Backend(Command::Server(ServerCommand::CreateInvite { room, max_age: 604_800, max_uses: 0 }))]
            if room == "discord:10:12"
    ));
    let invite = app.state.invite.clone().unwrap();
    assert_eq!(
        (invite.server.as_str(), invite.channel.as_str()),
        ("Test", "news")
    );
    assert!(invite.making && invite.link.is_none());
    assert!(
        app.dispatch(Action::Place(PlaceAction::MakeInvite {
            max_age: 3600,
            max_uses: 5
        }))
        .is_empty(),
        "one link at a time"
    );
    app.apply(Event::Server(ServerEvent::InviteMade {
        room: "discord:10:11".into(),
        result: Ok("elsewhere".into()),
    }));
    assert!(
        app.state.invite.as_ref().unwrap().link.is_none(),
        "another channel's"
    );
    app.apply(Event::Server(ServerEvent::InviteMade {
        room: "discord:10:12".into(),
        result: Ok("abc123".into()),
    }));
    let invite = app.state.invite.clone().unwrap();
    assert_eq!(invite.link.as_deref(), Some("https://discord.gg/abc123"));
    assert!(!invite.making);

    assert!(
        app.dispatch(Action::Place(PlaceAction::MakeInvite {
            max_age: 99,
            max_uses: 0
        }))
        .is_empty(),
        "only Discord's choices"
    );
    assert!(matches!(
        app.dispatch(Action::Place(PlaceAction::MakeInvite {
            max_age: 3600,
            max_uses: 5
        }))
        .as_slice(),
        [Effect::Backend(Command::Server(
            ServerCommand::CreateInvite {
                max_age: 3600,
                max_uses: 5,
                ..
            }
        ))]
    ));
    app.apply(Event::Server(ServerEvent::InviteMade {
        room: "discord:10:12".into(),
        result: Err("Could not make an invite: no".into()),
    }));
    let invite = app.state.invite.clone().unwrap();
    assert_eq!(
        invite.error.as_deref(),
        Some("Could not make an invite: no")
    );
    assert_eq!(
        invite.link.as_deref(),
        Some("https://discord.gg/abc123"),
        "the last one stays"
    );
    app.dispatch(Action::Place(PlaceAction::CloseInvite));
    assert!(app.state.invite.is_none());
}

#[test]
fn leaving_a_discord_server_asks_first_and_is_not_for_its_owner() {
    use MenuChoice::*;
    let mut app = discord_server();
    let server = "discord:10".to_owned();
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server(server.clone()),
    )));
    assert!(
        app.dispatch(Action::Place(PlaceAction::AskLeaveServer(server.clone())))
            .is_empty()
    );
    let dialog = app.state.leave.clone().unwrap();
    assert_eq!(
        (dialog.place.as_str(), dialog.name.as_str()),
        ("discord:10", "Test")
    );
    assert!(matches!(
        app.dispatch(Action::Place(PlaceAction::Leave)).as_slice(),
        [Effect::Backend(Command::Server(ServerCommand::LeaveServer { server }))] if server == "discord:10"
    ));
    assert!(
        app.dispatch(Action::Place(PlaceAction::Leave)).is_empty(),
        "once"
    );
    app.apply(Event::Server(ServerEvent::Left {
        place: server.clone(),
        result: Err("Couldn't leave the server: no".into()),
    }));
    let dialog = app.state.leave.clone().unwrap();
    assert!(!dialog.leaving);
    assert_eq!(
        dialog.error.as_deref(),
        Some("Couldn't leave the server: no")
    );
    app.dispatch(Action::Place(PlaceAction::Leave));
    app.apply(Event::Server(ServerEvent::Left {
        place: server.clone(),
        result: Ok(()),
    }));
    assert!(app.state.leave.is_none());
    // Its GUILD_DELETE takes it out of the list, and Icebreak back to the DMs.
    app.apply(discord_event(icebreak_discord_api::service::Snapshot {
        servers: vec![],
        ..icebreak_discord_api::service::Snapshot::clone(
            &crate::application::discord_snapshot(&app).unwrap(),
        )
    }));
    assert_eq!(app.state.navigation, Navigation::DirectMessages);
    assert!(app.state.servers.iter().all(|known| known.id != server));

    // Its owner may not; Discord asks them to hand it on or delete it.
    let mut app = discord_server();
    change_server(&mut app, |known| known.owner_id = Some("1".into()));
    assert!(!app.menu_choices("discord:10").contains(&LeaveServer));
    assert!(!app.header_choices("discord:10").contains(&LeaveServer));
    assert!(
        app.dispatch(Action::Place(PlaceAction::AskLeaveServer(
            "discord:10".into()
        )))
        .is_empty()
    );
    assert!(app.state.leave.is_none());
}

#[test]
fn server_privacy_reads_saves_and_reverts_on_failure() {
    use icebreak_discord_proto::settings::PrivacySettings;
    use icebreak_model::chat::ServerPrivacy;

    let mut app = discord_server();
    let server = "discord:10".to_owned();
    let mut snapshot = icebreak_discord_api::service::Snapshot::clone(
        &crate::application::discord_snapshot(&app).unwrap(),
    );
    snapshot.privacy = Arc::new(PrivacySettings {
        restricted_guilds: vec!["10".into()],
        ..Default::default()
    });
    app.apply(discord_event(snapshot.clone()));

    app.dispatch(Action::Place(PlaceAction::OpenServerPrivacy(
        server.clone(),
    )));
    let dialog = app.state.server_privacy.as_ref().expect("privacy dialog");
    assert!(!dialog.privacy.direct_messages);
    assert!(dialog.privacy.message_requests);
    assert!(dialog.privacy.activity_status);
    assert!(dialog.privacy.activity_joining);

    let next = ServerPrivacy {
        direct_messages: true,
        activity_status: false,
        ..dialog.privacy
    };
    let effects = app.dispatch(Action::Place(PlaceAction::SetServerPrivacy(next)));
    assert!(matches!(
        effects.as_slice(),
        [Effect::Backend(Command::Server(ServerCommand::SetServerPrivacy {
            server: id,
            privacy,
        }))] if *id == server && *privacy == next
    ));
    assert!(app.state.server_privacy.as_ref().unwrap().saving);

    // A failure reverts the dialog to the snapshot's values and records the error.
    app.apply(Event::Server(ServerEvent::ServerPrivacySaved {
        server,
        result: Err("Couldn't save privacy settings: nope".into()),
    }));
    let dialog = app.state.server_privacy.as_ref().unwrap();
    assert!(!dialog.saving);
    assert!(!dialog.privacy.direct_messages);
    assert!(dialog.privacy.activity_status);
    assert_eq!(
        dialog.error.as_deref(),
        Some("Couldn't save privacy settings: nope")
    );

    // A snapshot update from another device refreshes the open dialog.
    snapshot.privacy = Arc::new(PrivacySettings {
        activity_restricted_guilds: vec!["10".into()],
        ..Default::default()
    });
    app.apply(discord_event(snapshot));
    let dialog = app.state.server_privacy.as_ref().unwrap();
    assert!(dialog.privacy.direct_messages);
    assert!(!dialog.privacy.activity_status);

    app.dispatch(Action::Place(PlaceAction::CloseServerPrivacy));
    assert!(app.state.server_privacy.is_none());
}
