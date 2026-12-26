use super::*;

#[test]
fn a_folder_marks_its_servers_read() {
    let mut app = connected();
    let folder = icebreak_model::chat::ServerFolder {
        id: "discord-folder:7".into(),
        name: None,
        color: None,
    };
    let mut rooms = owned(&app.state.rooms);
    rooms.push(preview_room("standup", "standup", false, 3));
    let mut servers = owned(&app.state.servers);
    servers[0].folder = Some(folder.clone());
    servers.push(ChatServer {
        id: "work".into(),
        name: "Work".into(),
        channels: vec!["standup".into()],
        folder: Some(folder),
        ..servers[0].clone()
    });
    app.apply(matrix_index(RoomIndex {
        rooms: rooms.clone(),
        servers: servers.clone(),
    }));
    // Offered, greyed in the menu as Discord's is, and marking nothing.
    assert_eq!(
        app.state.menu_choices("discord-folder:7"),
        [MenuChoice::MarkRead]
    );
    assert!(
        !app.state.folder_unread("discord-folder:7"),
        "nothing unread"
    );
    assert!(
        !app.dispatch(Action::MarkRead("discord-folder:7".into()))
            .iter()
            .any(|effect| matches!(
                effect,
                Effect::Backend(Command::Room(RoomCommand::MarkRead { .. }))
            ))
    );

    for (id, unread) in [("general", 4), ("standup", 1)] {
        rooms.iter_mut().find(|room| room.id == id).unwrap().unread = unread;
    }
    app.apply(matrix_index(RoomIndex { rooms, servers }));
    assert!(app.state.folder_unread("discord-folder:7"));
    let marked: Vec<String> = app
        .dispatch(Action::MarkRead("discord-folder:7".into()))
        .into_iter()
        .filter_map(|effect| match effect {
            Effect::Backend(Command::Room(RoomCommand::MarkRead { room, .. })) => Some(room),
            _ => None,
        })
        .collect();
    assert_eq!(marked, ["general", "standup"]);
}

#[test]
fn a_folder_changes_its_servers_notifications_in_one_command() {
    use icebreak_model::chat::{Muting, NotificationChange};
    use icebreak_protocol::chat::ServerCommand;
    let mut app = connected();
    let folder = icebreak_model::chat::ServerFolder {
        id: "discord-folder:7".into(),
        name: None,
        color: None,
    };
    let mut servers = owned(&app.state.servers);
    servers[0].folder = Some(folder.clone());
    servers[0].discord = true;
    servers.push(ChatServer {
        id: "discord:20".into(),
        name: "Work".into(),
        channels: vec![],
        folder: Some(folder),
        ..servers[0].clone()
    });
    let first = servers[0].id.clone();
    app.apply(matrix_index(RoomIndex {
        rooms: owned(&app.state.rooms),
        servers,
    }));
    let change = NotificationChange::Mute(Muting::Minutes(15));
    let ask = |app: &mut Application| {
        app.dispatch(Action::Place(PlaceAction::ChangeNotifications {
            place: "discord-folder:7".into(),
            change,
        }))
    };
    assert!(ask(&mut app).is_empty(), "Discord isn't connected");
    // Without each server's settings, the menu leaves the folder's out.
    assert!(
        !app.menu_choices("discord-folder:7")
            .contains(&MenuChoice::MuteFolder)
    );
    app.state.discord_mut().online = true;
    let sent: Vec<_> = ask(&mut app)
        .into_iter()
        .filter_map(|effect| match effect {
            Effect::Backend(Command::Server(ServerCommand::FolderNotifications {
                servers,
                change,
            })) => Some((servers, change)),
            _ => None,
        })
        .collect();
    assert_eq!(sent, [(vec![first, "discord:20".to_owned()], change)]);
}

#[test]
fn menus_offer_what_fits_their_conversation_or_server() {
    use MenuChoice::*;
    let mut app = connected();
    let mut rooms = owned(&app.state.rooms);
    rooms
        .iter_mut()
        .find(|room| room.id == "general")
        .unwrap()
        .unread = 4;
    rooms
        .iter_mut()
        .find(|room| room.id == "games")
        .unwrap()
        .mentions = 1;
    let servers = owned(&app.state.servers);
    app.apply(matrix_index(RoomIndex { rooms, servers }));
    assert_eq!(
        app.state.menu_choices("dm"),
        [Profile, Pin, CopyLink, CopyId]
    );
    assert_eq!(
        app.state.menu_choices("general"),
        [MarkRead, CopyLink, CopyId]
    );
    assert_eq!(
        app.state.menu_choices("lounge"),
        [JoinVoice, CopyLink, CopyId]
    );
    assert_eq!(
        app.state.menu_choices("friends"),
        [MarkRead, CopyLink, CopyId]
    );
    assert!(app.state.menu_choices("gone").is_empty());

    let marked = |effects: Vec<Effect>| -> Vec<String> {
        effects
            .into_iter()
            .filter_map(|effect| match effect {
                Effect::Backend(Command::Room(RoomCommand::MarkRead { room, .. })) => Some(room),
                _ => None,
            })
            .collect()
    };
    assert_eq!(
        marked(app.dispatch(Action::MarkRead("general".into()))),
        ["general"]
    );
    assert!(
        marked(app.dispatch(Action::MarkRead("lounge".into()))).is_empty(),
        "nothing unread"
    );
    // A server marks each of its unread channels read.
    assert_eq!(
        marked(app.dispatch(Action::MarkRead("friends".into()))),
        ["general", "games"]
    );

    // The preview's rooms are on no network, and its calls join at once.
    let mut app = new_application();
    app.dispatch(Action::Preview);
    assert_eq!(app.state.menu_choices("lounge"), [JoinVoice]);
    assert!(app.state.menu_choices("friends").is_empty());
    app.dispatch(Action::RequestJoinVoice("lounge".into()));
    assert!(app.state.menu_choices("lounge").is_empty(), "already in it");

    // A Discord channel's people and messages offer its apps' user and
    // message commands under Apps, once a menu opening asked for its index.
    {
        use icebreak_discord_api::commands::CommandIndex;
        const GENERAL: &str = "discord:10:11";
        let mut app = discord_server();
        app.dispatch(Action::Overlay(OverlayAction::Navigate(
            Navigation::Server("discord:10".into()),
        )));
        app.dispatch(Action::SelectRoom(GENERAL.into()));
        assert!(!app.person_choices("2").contains(&Apps), "no index yet");
        let asked = app.dispatch(Action::Overlay(OverlayAction::AskAppCommands));
        assert!(
            asked.iter().any(|effect| matches!(effect,
            Effect::Backend(Command::Apps(AppsCommand::CommandIndex { room })) if room == GENERAL))
        );
        // Status Bot's Wave needs Use Application Commands, which Alice
        // lacks in "Test"; Notes is installed for her, so its work anywhere.
        let server = CommandIndex::parse(
            &serde_json::json!({
                "applications": [{"id": "7", "name": "Status Bot", "bot_id": "7", "flags": "0"}],
                "application_commands": [
                    {"id": "6", "type": 2, "application_id": "7", "name": "Wave", "description": "", "version": "1"}],
            }),
            false,
        );
        let own = CommandIndex::parse(
            &serde_json::json!({
                "applications": [{"id": "8", "name": "Notes", "flags": "0"}],
                "application_commands": [
                    {"id": "1", "type": 1, "application_id": "8", "name": "note", "description": "Keeps a note",
                     "integration_types": [1], "contexts": [0, 1, 2], "version": "1"},
                    {"id": "4", "type": 3, "application_id": "8", "name": "Save note", "description": "",
                     "integration_types": [1], "contexts": [0, 1, 2], "version": "1"},
                    {"id": "5", "type": 2, "application_id": "8", "name": "Note about", "description": "",
                     "integration_types": [1], "contexts": [0, 1, 2], "version": "1"}],
            }),
            true,
        );
        app.apply(Event::Apps(AppsEvent::CommandIndex {
            room: GENERAL.into(),
            index: Ok(Arc::new(own.merged(&server))),
        }));
        let names = |target| -> Vec<String> {
            app.commands_for_target(GENERAL, target)
                .into_iter()
                .map(|command| command.name)
                .collect()
        };
        assert_eq!(names(CommandTarget::Message), ["Save note"]);
        assert_eq!(names(CommandTarget::User), ["Note about"]);
        let choices = app.person_choices("2");
        assert!(choices.contains(&Apps));
        // Before how this account stands with them, as Discord's has it.
        if let Some(befriend) = choices.iter().position(|choice| *choice == AddFriend) {
            assert!(choices.iter().position(|choice| *choice == Apps) < Some(befriend));
        }
        assert!(
            !app.person_choices("@bob:matrix.org").contains(&Apps),
            "not on Discord"
        );

        let ran = |effects: Vec<Effect>| -> Vec<(String, Option<String>, serde_json::Value)> {
            effects
                .into_iter()
                .filter_map(|effect| match effect {
                    Effect::Backend(Command::Apps(AppsCommand::RunCommand(run))) => Some((
                        run.command["name"].as_str().unwrap_or_default().to_owned(),
                        run.target,
                        run.options,
                    )),
                    _ => None,
                })
                .collect()
        };
        let message = |item: &str, flags: u64| {
            Arc::new(ChatMessage {
                id: item.into(),
                item: item.into(),
                flags,
                ..Default::default()
            })
        };
        app.state.messages = Arc::new(vec![message("d:5", 0), message("d:6", 1 << 6)]);
        let run = |app: &mut Application, command: &str, target: &str| {
            ran(app.dispatch(Action::Overlay(OverlayAction::RunAppCommand {
                command: command.into(),
                target: Some(target.into()),
            })))
        };
        // On the message by its Discord id, and on the person, with no
        // options; each shows as sending.
        assert_eq!(
            run(&mut app, "4", "d:5"),
            [(
                "Save note".to_owned(),
                Some("5".to_owned()),
                serde_json::json!([])
            )]
        );
        assert_eq!(
            run(&mut app, "5", "2"),
            [(
                "Note about".to_owned(),
                Some("2".to_owned()),
                serde_json::json!([])
            )]
        );
        let sending = app
            .state
            .messages
            .iter()
            .filter(|message| message.item.starts_with("c:"))
            .count();
        assert_eq!(sending, 2);
        // Not on an answer only Alice sees, not a user command on a
        // message or a message command on a person, nor one she can't use.
        assert!(run(&mut app, "4", "d:6").is_empty());
        assert!(run(&mut app, "5", "d:5").is_empty());
        assert!(run(&mut app, "4", "2").is_empty());
        assert!(run(&mut app, "6", "2").is_empty());
    }
}

#[test]
fn someones_menu_blocks_and_unblocks_them_but_never_this_account() {
    use MenuChoice::*;
    use icebreak_discord_api::service::{BlockedUser, Friend, Snapshot, Status};
    use icebreak_model::chat::Profile;
    use icebreak_protocol::chat::RelationshipChange;
    let profile = "user profile overflow menu";
    let snapshot = |eve_blocked: bool| Snapshot {
        status: Status::Online,
        user_id: Some("1".into()),
        friends: vec!["2".into()].into(),
        friend_list: vec![Friend {
            tag: None,
            decoration: None,
            user_id: "2".into(),
            name: "Annie".into(),
            avatar: String::new(),
            nickname: None,
            since: None,
            presence: None,
            activity: None,
            activities: Default::default(),
            style: None,
        }]
        .into(),
        blocked: if eve_blocked {
            vec!["5".into()].into()
        } else {
            vec![].into()
        },
        blocked_list: if eve_blocked {
            vec![BlockedUser {
                user_id: "5".into(),
                name: "Eve".into(),
                username: None,
                avatar: String::new(),
            }]
            .into()
        } else {
            vec![].into()
        },
        ..Default::default()
    };
    let mut app = new_application();
    app.apply(discord_event(snapshot(false)));
    // Away from any conversation, as a mutual friend's or a linked profile
    // opens: a friend, a stranger, and this account, which can't block itself.
    assert_eq!(
        app.state.person_choices("2"),
        [
            Message,
            Call,
            AddNote,
            AddNickname,
            Unfriend,
            Ignore,
            Block,
            CopyId
        ]
    );
    assert_eq!(
        app.state.person_choices("5"),
        [AddFriend, Ignore, Block, CopyId]
    );
    assert_eq!(app.state.person_choices("1"), [CopyId]);
    app.apply(discord_event(snapshot(true)));
    assert_eq!(
        app.state.person_choices("5"),
        [Ignore, Unblock, CopyId],
        "no friend request to someone blocked"
    );
    app.apply(discord_event(snapshot(false)));

    // Blocking from a profile asks first, naming them as their profile does,
    // and then says it came from the profile's menu.
    app.state.profile = Some(Arc::new(ProfileView {
        profile: Profile {
            id: "5".into(),
            name: "Eve".into(),
            ..Default::default()
        },
        ..Default::default()
    }));
    assert!(
        app.dispatch(Action::Settings(SettingsAction::AskPerson {
            user: "5".into(),
            ask: PersonAsk::Block,
            location: profile,
        }))
        .is_empty()
    );
    let dialog = app.state.person_dialog.as_ref().unwrap();
    assert_eq!((dialog.name.as_str(), dialog.location), ("Eve", profile));
    assert!(matches!(
        app.dispatch(Action::Settings(SettingsAction::AnswerPerson(String::new()))).as_slice(),
        [Effect::Backend(Command::People(PeopleCommand::Relationship {
            user,
            change: RelationshipChange::Block,
            location: "user profile overflow menu",
        }))] if user == "5"
    ));
    // Not this account, whatever asks, even with its own profile open.
    app.state.profile = Some(Arc::new(ProfileView {
        profile: Profile {
            id: "1".into(),
            name: "Alice".into(),
            ..Default::default()
        },
        ..Default::default()
    }));
    assert!(
        app.dispatch(Action::Settings(SettingsAction::AskPerson {
            user: "1".into(),
            ask: PersonAsk::Block,
            location: profile,
        }))
        .is_empty()
    );
    assert_eq!(app.state.person_dialog, None);
    // Nor a request to someone blocked, whatever asks.
    app.apply(discord_event(snapshot(true)));
    assert!(app.dispatch(Action::Befriend("5".into())).is_empty());
}

#[test]
fn a_folders_settings_save_its_name_and_colour() {
    let mut app = connected();
    app.state.discord_mut().online = true;
    let mut servers = owned(&app.state.servers);
    servers[0].name = "Garden".into();
    servers[0].folder = Some(icebreak_model::chat::ServerFolder {
        id: "discord-folder:7".into(),
        name: None,
        color: None,
    });
    let rooms = owned(&app.state.rooms);
    app.apply(matrix_index(RoomIndex { rooms, servers }));
    assert!(
        app.menu_choices("discord-folder:7")
            .contains(&MenuChoice::FolderSettings)
    );
    let mut save = |name: &str, color| {
        app.dispatch(Action::Place(PlaceAction::OpenFolderSettings(
            "discord-folder:7".into(),
        )));
        let dialog = app.state.folder_dialog.as_ref().expect("it opens");
        assert_eq!(
            (dialog.placeholder.as_str(), &dialog.name),
            ("Garden", &None)
        );
        let sent = app.dispatch(Action::Place(PlaceAction::SaveFolder {
            name: name.into(),
            color,
        }));
        assert!(app.state.folder_dialog.is_none());
        sent.into_iter().find_map(|effect| match effect {
            Effect::Backend(Command::Server(ServerCommand::EditFolder {
                folder,
                name,
                color,
            })) => Some((folder, name, color)),
            _ => None,
        })
    };
    assert_eq!(save(" ", None), None, "nothing changed");
    assert_eq!(
        save(" Plants ", Some(0x2ecc71)),
        Some(("7".into(), Some("Plants".into()), Some(0x2ecc71)))
    );
}
