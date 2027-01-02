use super::*;

#[test]
fn discord_channels_and_categories_are_made_changed_and_deleted_from_their_menus() {
    use MenuChoice::*;
    use icebreak_discord_proto::ready::permission;
    use icebreak_model::chat::{ChannelKind, ChannelSettings};
    let mut app = discord_server();
    assert!(
        !app.menu_choices("discord:10").contains(&CreateChannel),
        "nobody may manage channels"
    );
    assert!(
        app.dispatch(Action::Place(PlaceAction::NewChannel {
            place: "discord:10".into(),
            kind: ChannelKind::Text
        }))
        .is_empty()
    );
    assert!(app.state.channel_dialog.is_none());
    assert!(
        !app.may_create_channel("discord:10:4"),
        "the \"+\" on a category heading needs Manage Channels"
    );
    change_server(&mut app, |server| {
        let bits =
            permission::VIEW_CHANNEL | permission::SEND_MESSAGES | permission::MANAGE_CHANNELS;
        server.put_role(
            &serde_json::json!({"id": "10", "name": "@everyone", "position": 0,
                                            "permissions": bits.to_string()}),
        );
    });
    assert!(app.may_create_channel("discord:10:4"));
    assert!(
        !app.may_create_channel("discord:10:11"),
        "a channel is no category"
    );
    assert!(!app.may_create_channel(""));
    assert_eq!(
        app.menu_choices("discord:10")[7..],
        [CreateChannel, CreateCategory, LeaveServer, CopyLink, CopyId]
    );
    assert_eq!(
        app.header_choices("discord:10"),
        [
            ServerBoost,
            ServerSettings,
            CreateChannel,
            CreateCategory,
            ServerNotifications,
            ServerPrivacy,
            EditServerProfile,
            HideMuted,
            ReportServer,
            LeaveServer,
            CopyServerInfo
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
            EditChannel,
            DuplicateChannel,
            CreateChannel,
            DeleteChannel,
            CopyId
        ]
    );
    assert_eq!(
        app.menu_choices("discord:10:4"),
        [
            MarkRead,
            ChannelMute,
            ChannelNotifications,
            EditChannel,
            DeleteChannel,
            CopyId
        ]
    );

    // From the server: text or voice, outside any category.
    app.dispatch(Action::Place(PlaceAction::NewChannel {
        place: "discord:10".into(),
        kind: ChannelKind::Text,
    }));
    let dialog = app.state.channel_dialog.clone().unwrap();
    assert_eq!(dialog.ask, ChannelAsk::Create { parent: None });
    assert_eq!(
        (dialog.server.as_str(), dialog.server_name.as_str()),
        ("discord:10", "Test")
    );
    let named = |name: &str| ChannelSettings {
        name: name.into(),
        ..Default::default()
    };
    assert!(
        app.dispatch(Action::Place(PlaceAction::SaveChannel {
            kind: ChannelKind::Text,
            settings: named("  ")
        }))
        .is_empty()
    );
    assert_eq!(
        app.state.channel_dialog.as_ref().unwrap().error.as_deref(),
        Some("Give it a name.")
    );
    assert!(matches!(
        app.dispatch(Action::Place(PlaceAction::SaveChannel { kind: ChannelKind::Text, settings: named(" Plans  For Later ") })).as_slice(),
        [Effect::Backend(Command::Server(ServerCommand::CreateChannel {
            server, kind: ChannelKind::Text, parent: None, copy_of: None, overwrites, settings
        }))] if server == "discord:10" && overwrites.is_empty() && settings.name == "plans-for-later"
    ));
    assert!(
        app.dispatch(Action::Place(PlaceAction::SaveChannel {
            kind: ChannelKind::Text,
            settings: named("again")
        }))
        .is_empty(),
        "one save at a time"
    );
    app.apply(Event::Server(ServerEvent::ChannelSaved(Err(
        "Couldn't make the channel: no".into(),
    ))));
    let dialog = app.state.channel_dialog.clone().unwrap();
    assert!(!dialog.saving);
    assert_eq!(
        dialog.error.as_deref(),
        Some("Couldn't make the channel: no")
    );
    assert!(matches!(
        app.dispatch(Action::Place(PlaceAction::SaveChannel { kind: ChannelKind::Voice, settings: named("Hang Out") })).as_slice(),
        [Effect::Backend(Command::Server(ServerCommand::CreateChannel {
            kind: ChannelKind::Voice, settings, ..
        }))] if settings.name == "Hang Out"
    ));
    app.apply(Event::Server(ServerEvent::ChannelSaved(Ok(Some(
        "discord:10:15".into(),
    )))));
    assert!(app.state.channel_dialog.is_none());

    // From a channel: one like it, in its category.
    app.dispatch(Action::Place(PlaceAction::NewChannel {
        place: "discord:10:14".into(),
        kind: ChannelKind::Text,
    }));
    let dialog = app.state.channel_dialog.clone().unwrap();
    assert_eq!(
        dialog.ask,
        ChannelAsk::Create {
            parent: Some("discord:10:4".into())
        }
    );
    assert_eq!(
        (dialog.name.as_str(), dialog.kind),
        ("Talk", ChannelKind::Voice)
    );
    app.dispatch(Action::Place(PlaceAction::CloseChannelDialog));

    app.dispatch(Action::Place(PlaceAction::NewChannel {
        place: "discord:10".into(),
        kind: ChannelKind::Category,
    }));
    assert!(
        matches!(
            app.dispatch(Action::Place(PlaceAction::SaveChannel { kind: ChannelKind::Voice, settings: named("Games Night") })).as_slice(),
            [Effect::Backend(Command::Server(ServerCommand::CreateChannel {
                kind: ChannelKind::Category, settings, ..
            }))] if settings.name == "Games Night"
        ),
        "a category stays one, and keeps its capitals"
    );
    app.dispatch(Action::Place(PlaceAction::CloseChannelDialog));

    // A text channel's settings open over the window, loading Overview
    // first.
    let general = "discord:10:11".to_owned();
    assert!(matches!(
        app.dispatch(Action::Place(PlaceAction::OpenChannelSettings(general.clone()))).as_slice(),
        [Effect::Backend(Command::Server(ServerCommand::ChannelSettings { room, .. }))] if *room == general
    ));
    let input = |app: &mut Application, input| {
        app.dispatch(Action::Place(PlaceAction::ChannelSettings(input)))
    };
    assert!(
        input(&mut app, ChannelInput::Save).is_empty(),
        "not before they're here"
    );
    let loaded = ChannelSettings {
        name: "general".into(),
        topic: "Say hi".into(),
        slowmode: 10,
        nsfw: false,
        ..Default::default()
    };
    app.apply(Event::Server(ServerEvent::ChannelLoaded {
        room: "discord:10:12".into(),
        result: Ok(ChannelSettings::default()),
    }));
    let screen = |app: &Application| app.state.channel_settings.clone().unwrap();
    assert!(screen(&app).overview.is_none(), "another channel's");
    app.apply(Event::Server(ServerEvent::ChannelLoaded {
        room: general.clone(),
        result: Ok(loaded.clone()),
    }));
    assert_eq!(screen(&app).overview.unwrap().1, loaded);
    input(&mut app, ChannelInput::Slowmode(7));
    assert!(!screen(&app).changed(), "only Discord's slowmodes");
    input(&mut app, ChannelInput::Slowmode(30));
    input(&mut app, ChannelInput::Name("General Chat".into()));
    assert!(screen(&app).changed());
    assert!(
        input(&mut app, ChannelInput::Close).is_empty() && screen(&app).nudge == 1,
        "closing waits for the bar"
    );
    assert!(matches!(
        input(&mut app, ChannelInput::Save).as_slice(),
        [Effect::Backend(Command::Server(ServerCommand::EditChannel {
            room, kind: ChannelKind::Text, settings, change_region: false
        }))] if *room == general && settings.slowmode == 30 && settings.topic == "Say hi"
            && settings.name == "general-chat"
    ));
    app.apply(Event::Server(ServerEvent::ChannelSaved(Ok(None))));
    assert!(!screen(&app).saving && !screen(&app).changed());
    input(&mut app, ChannelInput::Close);
    assert!(app.state.channel_settings.is_none());

    // A voice channel and a category have only their names.
    assert!(
        app.dispatch(Action::Place(PlaceAction::OpenChannelSettings(
            "discord:10:4".into()
        )))
        .is_empty()
    );
    assert_eq!(screen(&app).kind, ChannelKind::Category);
    assert_eq!(screen(&app).overview.unwrap().0.name, "Talk");
    input(&mut app, ChannelInput::Close);

    app.dispatch(Action::Place(PlaceAction::AskChannel(
        ChannelAsk::Duplicate(general.clone()),
    )));
    assert_eq!(
        app.state
            .channel_dialog
            .as_ref()
            .unwrap()
            .settings
            .as_ref()
            .unwrap()
            .name,
        "general"
    );
    assert!(matches!(
        app.dispatch(Action::Place(PlaceAction::SaveChannel { kind: ChannelKind::Text, settings: named("general") })).as_slice(),
        [Effect::Backend(Command::Server(ServerCommand::CreateChannel {
            copy_of: Some(copy), kind: ChannelKind::Text, ..
        }))] if *copy == general
    ));

    app.dispatch(Action::Place(PlaceAction::AskChannel(ChannelAsk::Delete(
        "discord:10:4".into(),
    ))));
    assert!(matches!(
        app.dispatch(Action::Place(PlaceAction::SaveChannel { kind: ChannelKind::Text, settings: ChannelSettings::default() })).as_slice(),
        [Effect::Backend(Command::Server(ServerCommand::DeleteChannel { room }))] if room == "discord:10:4"
    ));
    app.apply(Event::Server(ServerEvent::ChannelSaved(Ok(None))));
    assert!(app.state.channel_dialog.is_none());

    // Discord takes no changes while it's away.
    app.apply(discord_event(icebreak_discord_api::service::Snapshot {
        status: icebreak_discord_api::service::Status::Connecting,
        ..icebreak_discord_api::service::Snapshot::clone(
            &crate::application::discord_snapshot(&app).unwrap(),
        )
    }));
    assert!(!app.menu_choices("discord:10:11").contains(&EditChannel));
}

#[test]
fn a_new_channel_takes_its_categorys_permissions_and_can_be_private() {
    use icebreak_app_state::state::channel_settings::{CONNECT, VIEW_CHANNEL};
    use icebreak_model::chat::{ChannelKind, ChannelOverwrite, ChannelSettings};
    const MANAGE_CHANNELS: u64 = 1 << 4;
    let mut app = discord_server();
    change_server(&mut app, |server| {
        server.put_role(
            &serde_json::json!({"id": "10", "name": "@everyone", "position": 0,
                                "permissions": (VIEW_CHANNEL | MANAGE_CHANNELS).to_string()}),
        );
    });
    // What a new channel is sent with, and whether its dialog starts private.
    let made = |app: &mut Application, place: &str, kind, private: Option<bool>| {
        app.dispatch(Action::Place(PlaceAction::NewChannel {
            place: place.into(),
            kind,
        }));
        let dialog = app.state.channel_dialog.as_ref().unwrap();
        let starts = dialog.settings.as_ref().unwrap().private;
        let settings = ChannelSettings {
            name: "new".into(),
            private: private.unwrap_or(starts),
            ..Default::default()
        };
        let effects = app.dispatch(Action::Place(PlaceAction::SaveChannel { kind, settings }));
        app.dispatch(Action::Place(PlaceAction::CloseChannelDialog));
        app.state.channel_dialog = None;
        match effects.as_slice() {
            [
                Effect::Backend(Command::Server(ServerCommand::CreateChannel {
                    overwrites, ..
                })),
            ] => (starts, overwrites.clone()),
            _ => panic!("no channel made"),
        }
    };
    let denied = |overwrites: &[ChannelOverwrite]| {
        overwrites
            .iter()
            .find(|known| known.id == "10")
            .map_or(0, |known| known.deny)
    };

    let (starts, overwrites) = made(&mut app, "discord:10:4", ChannelKind::Text, None);
    assert!(!starts && overwrites.is_empty(), "an open category");
    let (_, overwrites) = made(&mut app, "discord:10:4", ChannelKind::Voice, Some(true));
    assert_eq!(denied(&overwrites), VIEW_CHANNEL | CONNECT);
    let mine: Vec<_> = overwrites.iter().filter(|known| known.member).collect();
    assert!(
        matches!(mine.as_slice(), [me] if me.allow == VIEW_CHANNEL | CONNECT && !me.id.is_empty()),
        "whoever made it keeps seeing it: {mine:?}"
    );
    let (_, alone) = made(&mut app, "discord:10", ChannelKind::Voice, Some(true));
    assert_eq!(alone, overwrites, "outside any category too");

    change_server(&mut app, |server| {
        server.put_channel(&serde_json::json!({
            "id": "4", "type": 4, "name": "Talk", "position": 0,
            "permission_overwrites": [
                {"id": "10", "type": 0, "allow": "0", "deny": VIEW_CHANNEL.to_string()},
                {"id": "20", "type": 0, "allow": VIEW_CHANNEL.to_string(), "deny": "0"},
                {"id": "1", "type": 1,
                 "allow": (VIEW_CHANNEL | MANAGE_CHANNELS).to_string(), "deny": "0"},
            ],
        }));
    });
    let (starts, overwrites) = made(&mut app, "discord:10:4", ChannelKind::Forum, None);
    assert!(starts, "private, as its category is");
    assert_eq!(denied(&overwrites), VIEW_CHANNEL);
    assert_eq!(overwrites.len(), 3, "with all its category lets in");
    let (_, overwrites) = made(&mut app, "discord:10:4", ChannelKind::Text, Some(false));
    assert_eq!(denied(&overwrites), 0, "opened to everyone");
}
