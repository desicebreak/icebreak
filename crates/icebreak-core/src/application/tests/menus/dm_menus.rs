use super::*;

#[test]
#[cfg(feature = "discord")]
fn a_group_dms_creator_is_its_owner_and_a_dm_has_none() {
    use icebreak_discord_api::service::{Conversation, Snapshot, Status};
    let mut app = connected();
    app.apply(discord_event(Snapshot {
        status: Status::Online,
        conversations: vec![
            Arc::new(Conversation {
                id: "30".into(),
                person: Some("2".into()),
                people: 2,
                ..Default::default()
            }),
            Arc::new(Conversation {
                id: "31".into(),
                group: true,
                people: 3,
                owner: Some("2".into()),
                ..Default::default()
            }),
        ],
        ..Default::default()
    }));
    assert_eq!(app.server_owner("discord:@me:31").as_deref(), Some("2"));
    assert_eq!(app.server_owner("discord:@me:30"), None);
}

#[test]
#[cfg(feature = "discord")]
fn a_discord_dms_menu_manages_its_person_and_notifications() {
    use MenuChoice::*;
    use icebreak_discord_api::service::{BlockedUser, Conversation, Friend, Snapshot, Status};
    use icebreak_model::chat::Muting;
    use icebreak_protocol::chat::RelationshipChange;
    let snapshot = |friends: bool, muted: bool, blocked: bool, ignored: bool| Snapshot {
        status: Status::Online,
        user_id: Some("1".into()),
        friends: if friends {
            vec!["2".into()].into()
        } else {
            vec![].into()
        },
        friend_list: if friends {
            vec![Friend {
                tag: None,
                decoration: None,
                user_id: "2".into(),
                name: "Annie".into(),
                avatar: String::new(),
                nickname: Some("Annie".into()),
                since: None,
                presence: None,
                activity: None,
                activities: Default::default(),
                style: None,
            }]
            .into()
        } else {
            vec![].into()
        },
        blocked: if blocked {
            vec!["2".into()].into()
        } else {
            vec![].into()
        },
        blocked_list: if blocked {
            vec![BlockedUser {
                user_id: "2".into(),
                name: "Annie".into(),
                username: None,
                avatar: String::new(),
            }]
            .into()
        } else {
            vec![].into()
        },
        ignored: if ignored {
            vec!["2".into()].into()
        } else {
            vec![].into()
        },
        conversations: vec![
            Arc::new(Conversation {
                id: "30".into(),
                name: "Annie".into(),
                person: Some("2".into()),
                people: 2,
                muted,
                ..Default::default()
            }),
            Arc::new(Conversation {
                id: "31".into(),
                name: "Group".into(),
                group: true,
                people: 3,
                ..Default::default()
            }),
        ],
        ..Default::default()
    };
    let mut app = new_application();
    app.apply(discord_event(snapshot(true, false, false, false)));
    let dm = "discord:@me:30";
    assert_eq!(
        app.state.menu_choices(dm),
        [
            Profile,
            Pin,
            AddFavorite,
            Call,
            AddNote,
            EditNickname,
            CloseDm,
            Unfriend,
            Ignore,
            Block,
            Mute,
            CopyLink,
            CopyId
        ]
    );
    // A group has no one person to manage.
    assert_eq!(
        app.state.menu_choices("discord:@me:31"),
        [
            Pin,
            AddFavorite,
            Call,
            EditGroup,
            Mute,
            LeaveGroup,
            CopyLink,
            CopyId
        ]
    );
    app.apply(discord_event(snapshot(false, true, true, true)));
    assert_eq!(
        app.state.menu_choices(dm),
        [
            Profile,
            Pin,
            AddFavorite,
            Call,
            AddNote,
            CloseDm,
            Unignore,
            Unblock,
            Unmute,
            CopyLink,
            CopyId
        ],
        "no nickname nor unfriending for someone who isn't a friend, nor a request to someone blocked"
    );
    app.apply(discord_event(snapshot(false, false, false, false)));
    assert!(app.state.menu_choices(dm).contains(&AddFriend));
    // In the DM, its person's menu, as their avatar or name opens it, is the
    // DM's, less what's about the conversation in the list.
    app.dispatch(Action::Open(dm.into()));
    let mut in_dm = app.state.menu_choices(dm);
    in_dm.retain(|choice| *choice != CopyLink);
    assert_eq!(app.state.person_choices("2"), in_dm);
    app.apply(discord_event(snapshot(false, true, true, true)));

    // Pinning puts it first on this device, until it's unpinned or closed.
    app.dispatch(Action::Pin {
        room: dm.into(),
        pinned: true,
    });
    assert_eq!(app.state.pinned, [dm]);
    assert_eq!(app.state.menu_choices(dm)[1], Unpin);
    assert!(matches!(
        app.dispatch(Action::CloseDm(dm.into())).as_slice(),
        [Effect::Backend(Command::People(PeopleCommand::CloseDm { room }))] if room == dm
    ));
    assert!(app.state.pinned.is_empty());

    // Muting goes to Discord; a menu that offers unmuting doesn't mute.
    assert!(
        app.dispatch(Action::Place(PlaceAction::MuteDm {
            room: dm.into(),
            muting: Muting::Minutes(15),
        }))
        .is_empty()
    );
    assert!(matches!(
        app.dispatch(Action::Place(PlaceAction::MuteDm { room: dm.into(), muting: Muting::Off })).as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::Mute { room, muting: Muting::Off }))] if room == dm
    ));

    // A note loads, then saves; the dialog closes once Discord has it.
    app.apply(discord_event(snapshot(true, false, false, false)));
    assert!(matches!(
        app.dispatch(Action::Settings(SettingsAction::AskPerson { user: "2".into(), ask: PersonAsk::Note, location: "ContextMenu" })).as_slice(),
        [Effect::Backend(Command::People(PeopleCommand::Note { user }))] if user == "2"
    ));
    assert_eq!(app.state.person_dialog.as_ref().unwrap().text, None);
    assert!(
        app.dispatch(Action::Settings(SettingsAction::AnswerPerson(
            "early".into()
        )))
        .is_empty(),
        "not before the note is here"
    );
    app.apply(Event::People(PeopleEvent::Note {
        user: "2".into(),
        result: Ok("Likes tea".into()),
    }));
    assert_eq!(
        app.state.person_dialog.as_ref().unwrap().text.as_deref(),
        Some("Likes tea")
    );
    assert!(matches!(
        app.dispatch(Action::Settings(SettingsAction::AnswerPerson(" Likes coffee ".into()))).as_slice(),
        [Effect::Backend(Command::People(PeopleCommand::SetNote { user, note }))]
            if user == "2" && note == "Likes coffee"
    ));
    app.apply(Event::People(PeopleEvent::PersonSaved(Err(
        "Discord refused".into(),
    ))));
    let dialog = app.state.person_dialog.as_ref().unwrap();
    assert!(!dialog.saving && dialog.error.as_deref() == Some("Discord refused"));
    app.dispatch(Action::Settings(SettingsAction::AnswerPerson(
        "Likes coffee".into(),
    )));
    app.apply(Event::People(PeopleEvent::PersonSaved(Ok(()))));
    assert_eq!(app.state.person_dialog, None);

    // The nickname starts from the one there is.
    app.dispatch(Action::Settings(SettingsAction::AskPerson {
        user: "2".into(),
        ask: PersonAsk::Nickname,
        location: "ContextMenu",
    }));
    assert_eq!(
        app.state.person_dialog.as_ref().unwrap().text.as_deref(),
        Some("Annie")
    );
    app.dispatch(Action::Settings(SettingsAction::ClosePersonDialog));

    // Blocking asks first; ignoring doesn't.
    assert!(
        app.dispatch(Action::Settings(SettingsAction::AskPerson {
            user: "2".into(),
            ask: PersonAsk::Block,
            location: "ContextMenu",
        }))
        .is_empty()
    );
    assert!(matches!(
        app.dispatch(Action::Settings(SettingsAction::AnswerPerson(String::new()))).as_slice(),
        [Effect::Backend(Command::People(PeopleCommand::Relationship {
            user,
            change: RelationshipChange::Block,
            location: "ContextMenu",
        }))] if user == "2"
    ));
    assert_eq!(app.state.person_dialog, None);
    assert!(matches!(
        app.dispatch(Action::Settings(SettingsAction::ChangeRelationship {
            user: "2".into(),
            change: RelationshipChange::Ignore,
            location: "ContextMenu",
        }))
        .as_slice(),
        [Effect::Backend(Command::People(
            PeopleCommand::Relationship { .. }
        ))]
    ));
}

#[test]
fn matrix_peoples_menus_offer_a_dm_but_not_to_this_account() {
    use MenuChoice::*;
    let mut app = connected();
    // In an open room, a Matrix ID is enough for a profile card.
    assert_eq!(app.state.person_choices("@alice:test"), [Profile, CopyId]);
    // In their own DM, someone's menu is the DM's.
    assert_eq!(
        app.state.person_choices("@dm:preview.local"),
        [Profile, Pin, CopyId]
    );
    assert_eq!(
        app.state.person_choices("@bob:test"),
        [Profile, Message, CopyId]
    );
    // An existing DM opens; a new one starts.
    app.dispatch(Action::SelectRoom("general".into()));
    app.dispatch(Action::MessagePerson("@dm:preview.local".into()));
    assert_eq!(app.state.selected.as_deref(), Some("dm"));
    assert!(matches!(
        app.dispatch(Action::MessagePerson("@bob:test".into())).as_slice(),
        [Effect::Backend(Command::People(PeopleCommand::StartDm { id, discord: false }))] if id == "@bob:test"
    ));
}

#[test]
fn channel_favorites_navigate_without_crossing_to_the_source_server() {
    let mut app = connected();
    let mut rooms = owned(&app.state.rooms);
    rooms[0].id = "discord:@me:42".into();
    rooms[0].network = Network::Discord;
    rooms[0].capabilities = Network::Discord.capabilities();
    rooms[1].id = "discord:10:43".into();
    rooms[1].network = Network::Discord;
    rooms[1].capabilities = Network::Discord.capabilities();
    app.state.rooms = rooms.into_iter().map(Arc::new).collect();
    app.state.discord_mut().online = true;
    app.state.discord_mut().favorites = ["42", "43"]
        .into_iter()
        .map(|id| icebreak_model::chat::ChannelFavorite {
            id: id.into(),
            reference: true,
            ..Default::default()
        })
        .collect();
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Favorites,
    )));
    assert_eq!(app.state.scoped_rooms().count(), 2);
    app.dispatch(Action::SelectRoom("discord:10:43".into()));
    assert_eq!(app.state.navigation, Navigation::Favorites);
    assert_eq!(app.state.selected.as_deref(), Some("discord:10:43"));
    // Taking it off comes near the end, as in Discord's menus.
    assert!(app.state.menu_choices("discord:10:43").ends_with(&[
        MenuChoice::RemoveFavorite,
        MenuChoice::CopyLink,
        MenuChoice::CopyId
    ]));
    let effects = app.dispatch(Action::Place(PlaceAction::FavoriteChannel {
        room: "discord:10:43".into(),
        favorite: false,
    }));
    assert!(effects.iter().any(|effect| matches!(
        effect,
        Effect::Backend(Command::Room(RoomCommand::FavoriteChannel {
            favorite: false,
            ..
        }))
    )));
    // Writes are confirmed by a snapshot, so a failed request leaves the list.
    app.apply(Event::Room(RoomEvent::ChannelFavorited(Err(
        "Offline".into()
    ))));
    assert!(app.state.is_channel_favorite("discord:10:43"));
    assert!(app.state.notice.as_deref().unwrap().contains("Offline"));
    app.state.discord_mut().online = false;
    assert!(
        !app.state
            .menu_choices("discord:10:43")
            .contains(&MenuChoice::RemoveFavorite)
    );
}
