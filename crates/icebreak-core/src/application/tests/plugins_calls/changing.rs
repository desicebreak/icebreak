use super::*;

/// `ui.open_beside` shows a room beside the friends list too, where
/// nothing is selected, and it stays as the friends list opens, as the
/// owner's split view does.
#[test]
fn a_room_shows_beside_the_friends_list() {
    use icebreak_app_state::plugins::state::AppCall;
    let mut app = unread_and_a_discord_dm();
    app.apply(Event::Account(AccountEvent::Rooms(
        icebreak_model::chat::RoomIndex {
            rooms: vec![
                icebreak_model::chat::ChatRoom {
                    network: icebreak_model::network::Network::Discord,
                    person: Some("7".into()),
                    ..preview_room("discord:@me:7", "Sam", true, 2)
                },
                icebreak_model::chat::ChatRoom {
                    network: icebreak_model::network::Network::Discord,
                    person: Some("8".into()),
                    ..preview_room("discord:@me:8", "Kai", true, 2)
                },
            ],
            servers: vec![],
        },
    )));
    app.dispatch(AppAction::SelectRoom("discord:@me:8".into()));
    let (_, answer) = app.plugins_call(
        &plugin(),
        AppCall::OpenBeside {
            room: "discord:@me:7".into(),
        },
    );
    assert!(matches!(answer, HostReturn::Ok(_)), "{answer:?}");
    app.dispatch(AppAction::Overlay(OverlayAction::Navigate(
        icebreak_app_state::Navigation::DirectMessages,
    )));
    app.dispatch(AppAction::Overlay(OverlayAction::OpenDmScreen(
        icebreak_app_state::DmScreen::Friends,
    )));
    assert_eq!(app.state.selected, None, "the friends list");
    assert!(
        app.state
            .aside
            .as_ref()
            .is_some_and(|aside| aside.split && aside.room == "discord:@me:7"),
        "it stays beside the friends list"
    );
    app.plugins_call(&plugin(), AppCall::CloseBeside);
    let (_, answer) = app.plugins_call(
        &plugin(),
        AppCall::OpenBeside {
            room: "discord:@me:8".into(),
        },
    );
    assert!(
        matches!(answer, HostReturn::Ok(_)),
        "opened beside the friends list: {answer:?}"
    );
}

/// A plugin's notification names its plugin and the room a click opens,
/// refuses a room nobody can see, and the click opens that room.
#[test]
fn a_click_on_a_plugins_notification_opens_its_room() {
    let mut app = unread_and_a_discord_dm();
    let click = |room: &str| {
        icebreak_plugins_ui::ui::Click::asked(Some(room.into()), Some("r1".into())).map(Box::new)
    };
    let (effects, answer) = app.plugins_call(
        &plugin(),
        icebreak_app_state::plugins::state::AppCall::Notify {
            text: "time to go".into(),
            click: click("discord:@me:7"),
            buttons: Vec::new(),
        },
    );
    assert!(matches!(answer, HostReturn::Ok(_)));
    let [AppEffect::Notify(alert)] = effects.as_slice() else {
        panic!("one notification, not {}", effects.len());
    };
    assert_eq!(alert.room, "discord:@me:7");
    assert!(alert.title.ends_with(" plugin"), "{}", alert.title);
    assert_eq!(
        alert.plugin,
        Some(icebreak_protocol::chat::PluginAlert {
            plugin: plugin().to_string(),
            click: true,
            id: "r1".into(),
            room: Some("discord:@me:7".into()),
            buttons: Vec::new(),
            own: false,
        })
    );

    let (effects, answer) = app.plugins_call(
        &plugin(),
        icebreak_app_state::plugins::state::AppCall::Notify {
            text: "time to go".into(),
            click: click("nowhere"),
            buttons: Vec::new(),
        },
    );
    assert!(effects.is_empty());
    assert!(matches!(answer, HostReturn::Error { .. }));

    assert_ne!(app.state.selected.as_deref(), Some("discord:@me:7"));
    app.dispatch(AppAction::Overlay(OverlayAction::PluginInput(
        icebreak_plugins_ui::Input::Clicked {
            plugin: plugin().to_string(),
            notification: true,
            id: "r1".into(),
            room: Some("discord:@me:7".into()),
            message: None,
            toast: None,
        },
    )));
    assert_eq!(app.state.selected.as_deref(), Some("discord:@me:7"));
}

/// §17.2's navigation group, which writes nothing itself: it leaves the
/// composer in the state a click on Reply or Edit leaves it in.
#[test]
fn a_plugin_starts_a_reply_and_an_edit() {
    let mut app = with_message(a_message("m1"));
    let (_, answer) = app.plugins_call(
        &plugin(),
        icebreak_app_state::plugins::state::AppCall::StartReply {
            room: "dm".into(),
            message: "m1".into(),
        },
    );
    assert!(matches!(answer, HostReturn::Ok(_)));
    assert!(matches!(
        app.state.compose.get("dm"),
        Some(Compose::Reply { item, .. }) if item == "m1"
    ));

    app.plugins_call(
        &plugin(),
        icebreak_app_state::plugins::state::AppCall::StartEdit {
            room: "dm".into(),
            message: "m1".into(),
        },
    );
    assert!(matches!(
        app.state.edit(),
        Some(edit) if edit.item == "m1"
    ));

    // A message the open conversation doesn't hold is refused rather than
    // guessed at.
    let (_, answer) = app.plugins_call(
        &plugin(),
        icebreak_app_state::plugins::state::AppCall::StartReply {
            room: "dm".into(),
            message: "not-here".into(),
        },
    );
    assert!(matches!(answer, HostReturn::Error { .. }));
}

/// §17.2's messages group: the reactions Icebreak holds for a message.
#[test]
fn a_plugin_reads_the_reactions_the_open_timeline_holds() {
    let mut message = a_message("m1");
    message.reactions = vec![icebreak_model::chat::Reaction {
        key: "👍".into(),
        count: 2,
        mine: true,
    }];
    let mut app = with_message(message);
    let (_, answer) = app.plugins_call(
        &plugin(),
        icebreak_app_state::plugins::state::AppCall::Reactors {
            room: "dm".into(),
            message: "m1".into(),
        },
    );
    assert_eq!(
        answer,
        HostReturn::Ok(serde_json::json!([
            { "emoji": "👍", "key": "👍", "count": 2, "me": true }
        ]))
    );

    let (_, answer) = app.plugins_call(
        &plugin(),
        icebreak_app_state::plugins::state::AppCall::Reactors {
            room: "dm".into(),
            message: "elsewhere".into(),
        },
    );
    assert!(matches!(answer, HostReturn::Error { .. }));
}

/// §17.2's servers group: Icebreak's own permissions decide, so a plugin
/// gets no further than the person would.
#[test]
fn a_plugin_changes_a_server_only_where_the_person_may() {
    let mut app = connected();
    app.apply(Event::Account(AccountEvent::Rooms(
        icebreak_model::chat::RoomIndex {
            rooms: vec![preview_room("dm", "DM", true, 2)],
            servers: vec![icebreak_model::chat::ChatServer {
                id: "discord:10".into(),
                name: "Friends".into(),
                discord: true,
                ..Default::default()
            }],
        },
    )));
    for request in [
        icebreak_app_state::plugins::state::AppCall::PauseInvites {
            server: "discord:10".into(),
            invites: true,
            dms: false,
            hours: 1,
        },
        icebreak_app_state::plugins::state::AppCall::AddEmoji {
            server: "discord:10".into(),
            name: "bug".into(),
            image: b"\x89PNG\r\n\x1a\n".to_vec(),
        },
        icebreak_app_state::plugins::state::AppCall::AddSticker {
            server: "discord:10".into(),
            name: "bug".into(),
            tags: "🐛".into(),
            description: String::new(),
            image: b"\x89PNG\r\n\x1a\n".to_vec(),
        },
    ] {
        let (effects, answer) = app.plugins_call(&plugin(), request);
        assert!(effects.is_empty(), "nothing is asked of Discord");
        assert!(
            matches!(answer, HostReturn::Error { .. }),
            "no permission there, so no change"
        );
    }
}

/// One id per kind: a decorator is told who wrote a row by the person id
/// every other surface sends, beside the name the row shows, and the text
/// as Discord holds it.
#[test]
fn a_decorator_is_told_the_author_by_id() {
    let mut message = a_message("d:5");
    message.sender = "discord:2222".into();
    message.author = "Bob".into();
    message.body = "hi :pog:".into();
    message.emoji = vec![icebreak_model::chat::CustomEmoji {
        text: ":pog:".into(),
        id: "10".into(),
        animated: false,
        usable: true,
        picture: String::new(),
    }];
    let request = icebreak_app_plugins::events::decorate_request("discord:1:2", &message, None);
    assert_eq!(request.author, "2222", "never the name");
    assert_eq!(request.author_name, "Bob");
    assert_eq!(request.body, "hi :pog:");
    assert_eq!(request.body_raw, "hi <:pog:10>");
    assert_eq!(request.message, "d:5");
}

/// The account is named by its Discord id, as its messages name it, and
/// `account_ready` waits for that id rather than saying `Discord`.
#[test]
fn a_plugin_is_given_the_accounts_own_id() {
    let mut app = new_application();
    app.apply(Event::Account(AccountEvent::Connected {
        user: "Discord".into(),
        trusted: true,
        storage: "test",
    }));
    assert_eq!(
        icebreak_app_plugins::events::plugin_account(&app.state),
        None
    );
    assert_eq!(
        app.plugin_account_waiting,
        Some(true),
        "account_ready waits for Discord to say whose account it is"
    );
    app.state.discord_user = Some("1111".into());
    assert_eq!(
        icebreak_app_plugins::events::plugin_account(&app.state).as_deref(),
        Some("1111")
    );
    let matrix = unread_and_a_discord_dm();
    assert_eq!(
        icebreak_app_plugins::events::plugin_account(&matrix.state).as_deref(),
        Some("1"),
        "the Discord account's id, when there is one"
    );
}

/// `messages.react` takes an emoji in every shape a plugin is handed one,
/// and adds or takes away only when asked to.
#[test]
fn a_reaction_takes_every_shape_and_adds_only_when_asked() {
    let mut message = a_message("m1");
    message.reactions = vec![icebreak_model::chat::Reaction {
        key: "👍".into(),
        count: 2,
        mine: true,
    }];
    message.emoji = vec![icebreak_model::chat::CustomEmoji {
        text: ":pog:".into(),
        id: "10".into(),
        animated: true,
        usable: true,
        picture: String::new(),
    }];
    let mut app = with_message(message);
    let react =
        |emoji: &str, add: Option<bool>| icebreak_app_state::plugins::state::AppCall::React {
            room: "dm".into(),
            message: "m1".into(),
            emoji: emoji.into(),
            add,
        };
    let sent = |effects: &[AppEffect]| match effects {
        [AppEffect::Backend(Command::Room(RoomCommand::React { key, .. }))] => Some(key.clone()),
        _ => None,
    };
    for shape in ["pog:10", "<a:pog:10>", "a:pog:10", ":pog:"] {
        let (effects, answer) = app.plugins_call(&plugin(), react(shape, Some(true)));
        assert!(matches!(answer, HostReturn::Ok(_)), "{shape}");
        assert_eq!(sent(&effects).as_deref(), Some("pog:10"), "{shape}");
    }
    let (effects, answer) = app.plugins_call(&plugin(), react("👍", Some(true)));
    assert!(matches!(answer, HostReturn::Ok(_)));
    assert!(effects.is_empty(), "given already, so adding leaves it");
    let (effects, _) = app.plugins_call(&plugin(), react("👍", Some(false)));
    assert_eq!(sent(&effects).as_deref(), Some("👍"), "taken away");
    let (effects, _) = app.plugins_call(&plugin(), react("👍", None));
    assert_eq!(sent(&effects).as_deref(), Some("👍"), "a toggle as before");
    let (effects, answer) = app.plugins_call(&plugin(), react(":nope:", None));
    assert!(effects.is_empty());
    assert!(
        matches!(answer, HostReturn::Error { .. }),
        "no emoji of that name"
    );
}

/// A server by the bare guild `servers.list` hands out is the one its
/// calls reach, as `discord:<guild>` still is.
#[test]
fn a_server_is_reached_by_its_bare_id() {
    let mut app = connected();
    app.apply(Event::Account(AccountEvent::Rooms(
        icebreak_model::chat::RoomIndex {
            rooms: vec![preview_room("dm", "DM", true, 2)],
            servers: vec![icebreak_model::chat::ChatServer {
                id: "discord:10".into(),
                name: "Friends".into(),
                discord: true,
                ..Default::default()
            }],
        },
    )));
    for place in ["10", "discord:10"] {
        let (_, answer) = app.plugins_call(
            &plugin(),
            icebreak_app_state::plugins::state::AppCall::MarkRead { room: place.into() },
        );
        assert!(matches!(answer, HostReturn::Ok(_)), "{place} is the server");
    }
    let (_, answer) = app.plugins_call(
        &plugin(),
        icebreak_app_state::plugins::state::AppCall::MarkRead { room: "99".into() },
    );
    assert!(
        matches!(answer, HostReturn::Error { .. }),
        "a guild the account isn't in is refused"
    );
    assert_eq!(app.plugin_place("10"), "discord:10");
    assert_eq!(app.plugin_place("99"), "99", "a guild the account isn't in");
}

/// Audio: what isn't a sound, and words that aren't any, are refused here
/// rather than at the speakers.
#[test]
fn a_sound_that_isnt_one_is_refused_and_so_is_silence_spoken() {
    // The refusal is in the log too, with whose sound it was and why.
    #[derive(Clone, Default)]
    struct Logged(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
    impl std::io::Write for Logged {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let logged = Logged::default();
    let writer = logged.clone();
    let logger = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let _logging = tracing::subscriber::set_default(logger);

    let mut app = connected();
    let (effects, answer) = app.plugins_call(
        &plugin(),
        icebreak_app_state::plugins::state::AppCall::PlaySound {
            sound: b"not a sound".to_vec(),
            volume: None,
        },
    );
    assert!(effects.is_empty());
    assert!(matches!(answer, HostReturn::Error { .. }));
    let log = String::from_utf8(logged.0.lock().unwrap().clone()).unwrap();
    assert!(log.contains("WARN"), "{log}");
    assert!(log.contains("a plugin's sound was refused"), "{log}");
    assert!(log.contains(plugin().as_str()), "{log}");

    let (_, answer) = app.plugins_call(
        &plugin(),
        icebreak_app_state::plugins::state::AppCall::Speak {
            text: "   ".into(),
            voice: None,
            rate: None,
            volume: None,
        },
    );
    assert!(matches!(answer, HostReturn::Error { .. }));
}
