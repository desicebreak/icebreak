use super::*;
use icebreak_model::chat::Reacts;

#[test]
fn new_dms_find_people_on_both_networks_and_open_once_listed() {
    let mut app = connected();
    assert!(matches!(
        app.dispatch(Action::OpenNewDm).as_slice(),
        [Effect::Backend(Command::People(PeopleCommand::FindPeople { query }))] if query.is_empty()
    ));
    app.dispatch(Action::NewDmQuery("sa".into()));
    let contact = |id: &str, name: &str, discord: bool| Contact {
        id: id.into(),
        name: name.into(),
        avatar: None,
        detail: String::new(),
        discord,
    };
    app.apply(Event::People(PeopleEvent::People {
        query: "sa".into(),
        discord: false,
        people: vec![contact("@sam:test", "Sam", false)],
    }));
    app.apply(Event::People(PeopleEvent::People {
        query: "sa".into(),
        discord: true,
        people: vec![contact("5", "Sasha", true)],
    }));
    // An answer to an older query is dropped.
    app.apply(Event::People(PeopleEvent::People {
        query: "s".into(),
        discord: true,
        people: vec![contact("6", "Sid", true)],
    }));
    let new_dm = app.state.new_dm.clone().unwrap();
    let names: Vec<_> = new_dm.people().map(|person| person.name.as_str()).collect();
    assert_eq!(names, ["Sasha", "Sam"]);
    assert!(matches!(
        app.dispatch(Action::StartDm(new_dm.matrix[0].clone())).as_slice(),
        [Effect::Backend(Command::People(PeopleCommand::StartDm { id, discord: false }))] if id == "@sam:test"
    ));
    assert!(
        app.dispatch(Action::StartDm(new_dm.matrix[0].clone()))
            .is_empty(),
        "one at a time"
    );
    app.apply(Event::People(PeopleEvent::DmStarted(Err("offline".into()))));
    let new_dm = app.state.new_dm.as_ref().unwrap();
    assert!(!new_dm.starting && new_dm.error.as_deref() == Some("offline"));
    app.dispatch(Action::StartDm(contact("@sam:test", "Sam", false)));
    // The room isn't listed yet; it opens when it is.
    app.apply(Event::People(PeopleEvent::DmStarted(Ok("!sam".into()))));
    assert!(app.state.new_dm.is_none());
    assert_eq!(app.state.selected.as_deref(), Some("dm"));
    let mut rooms = owned(&app.state.rooms);
    rooms.push(preview_room("!sam", "Sam", true, 2));
    let effects = app.apply(matrix_index(RoomIndex {
        rooms,
        servers: owned(&app.state.servers),
    }));
    assert_eq!(app.state.selected.as_deref(), Some("!sam"));
    assert!(
        effects
            .iter()
            .any(|effect| matches!(effect, Effect::Backend(Command::Room(RoomCommand::Open(id))) if id == "!sam"))
    );
}

#[test]
fn discord_text_channels_write_without_matrix_trust_and_read_once_read() {
    use icebreak_discord_api::service::{Snapshot, Status};
    use icebreak_discord_proto::ready::{Access, Channel, Server};
    let snapshot = |unread: bool| Snapshot {
        status: Status::Online,
        servers: vec![marked(
            Server {
                id: "10".into(),
                name: "Test".into(),
                text_channels: vec![
                    Channel {
                        id: "21".into(),
                        name: "general".into(),
                        ..Default::default()
                    },
                    Channel {
                        id: "22".into(),
                        name: "news".into(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            &[
                (
                    "21",
                    ChannelMarks {
                        unread,
                        ..Default::default()
                    },
                ),
                (
                    "22",
                    ChannelMarks {
                        access: Access::Locked,
                        ..Default::default()
                    },
                ),
            ],
        )],
        ..Default::default()
    };
    let mut app = connected();
    app.state.primary_mut().trusted = false;
    app.dispatch(Action::SyncDiscordReads(true));
    app.apply(discord_event(snapshot(true)));
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server("discord:10".into()),
    )));
    let effects = app.dispatch(Action::SelectRoom("discord:10:21".into()));
    assert!(matches!(
        effects.as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::Open(id)))] if id == "discord:10:21"
    ));
    let effects = app.apply(Event::Room(RoomEvent::Timeline {
        room: "discord:10:21".into(),
        messages: timeline(vec![]),
    }));
    assert!(effects.is_empty(), "shown, but not read yet");
    // Read once its newest message is in view, with the window in front.
    assert!(matches!(
        app.dispatch(Action::Reading(true)).as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::MarkRead { room, sync: true }))] if room == "discord:10:21"
    ));
    assert!(app.state.can_write(), "Discord doesn't need Matrix trust");
    assert!(app.state.can_attach());
    assert!(
        app.apply(discord_event(snapshot(false))).is_empty(),
        "a read channel isn't marked again"
    );

    app.apply(Event::Room(RoomEvent::Timeline {
        room: "discord:10:21".into(),
        messages: timeline(vec![ChatMessage {
            item: "d:1".into(),
            body: "kept".into(),
            ..Default::default()
        }]),
    }));
    app.apply(Event::People(PeopleEvent::Members {
        room: "discord:10:21".into(),
        members: Ok(vec![]),
    }));
    app.dispatch(Action::SelectRoom("discord:10:22".into()));
    assert!(!app.state.room_ready, "a channel not shown before loads");
    app.apply(Event::Room(RoomEvent::Timeline {
        room: "discord:10:22".into(),
        messages: timeline(vec![ChatMessage {
            item: "d:2".into(),
            body: "Out now".into(),
            can_react: true,
            ..Default::default()
        }]),
    }));
    assert!(!app.state.can_write(), "read-only channel");
    // It takes reactions all the same, as Add Reactions isn't sending.
    assert_eq!(app.state.reacts_in("discord:10:22"), Reacts::Any);
    let effects = app.dispatch(Action::React {
        item: "d:2".into(),
        key: "🎉".into(),
    });
    assert!(matches!(
        effects.as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::React { room, .. }))] if room == "discord:10:22"
    ));
    // Returning restores the member list but waits for current messages.
    app.dispatch(Action::SelectRoom("discord:10:21".into()));
    assert!(!app.state.room_ready);
    assert!(app.state.messages.is_empty());
    assert_eq!(app.state.members, Some(Ok(Arc::new(vec![]))));
    app.apply(Event::Room(RoomEvent::Timeline {
        room: "discord:10:21".into(),
        messages: timeline(vec![]),
    }));
    app.apply(discord_event(Snapshot {
        status: Status::Offline("Reconnecting".into()),
        ..snapshot(false)
    }));
    assert!(!app.state.can_write(), "sending waits for Discord");
    assert_eq!(app.state.reacts_in("discord:10:21"), Reacts::None);
}

#[test]
fn discord_dms_list_with_their_pictures_and_read_once_read() {
    use icebreak_discord_api::service::{Conversation, Snapshot, Status};
    let mut app = connected();
    app.state.primary_mut().trusted = false;
    let effects = app.apply(discord_event(Snapshot {
        status: Status::Online,
        conversations: vec![
            Arc::new(Conversation {
                id: "30".into(),
                name: "Ann".into(),
                avatar: Some("ann.png".into()),
                people: 2,
                unread: true,
                mentions: 2,
                ..Default::default()
            }),
            Arc::new(Conversation {
                id: "31".into(),
                name: "Weekend".into(),
                group: true,
                people: 3,
                ..Default::default()
            }),
        ],
        ..Default::default()
    }));
    assert!(
        !effects.iter().any(|effect| matches!(
            effect,
            Effect::Backend(Command::Media(MediaCommand::Pictures(urls))) if urls.iter().any(|url| url == "ann.png")
        )),
        "off-screen list avatars wait for the UI"
    );
    assert!(matches!(
        app.dispatch(Action::LoadPictures(vec!["ann.png".into()])).as_slice(),
        [Effect::Backend(Command::Media(MediaCommand::Pictures(urls)))] if urls == &["ann.png"]
    ));
    let listed: Vec<_> = app
        .state
        .scoped_rooms()
        .filter(|room| room.network == Network::Discord)
        .map(|room| (room.id.as_str(), room.members, room.mentions))
        .collect();
    assert_eq!(
        listed,
        [("discord:@me:30", 2, 2), ("discord:@me:31", 3, 0)],
        "Discord's order, after the Matrix DMs"
    );
    let effects = app.dispatch(Action::SelectRoom("discord:@me:30".into()));
    assert!(matches!(
        effects.as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::Open(id)))] if id == "discord:@me:30"
    ));
    app.dispatch(Action::Reading(true));
    let effects = app.apply(Event::Room(RoomEvent::Timeline {
        room: "discord:@me:30".into(),
        messages: timeline(vec![]),
    }));
    assert!(
        matches!(
            effects.as_slice(),
            [Effect::Backend(Command::Room(RoomCommand::MarkRead { room, .. }))] if room == "discord:@me:30"
        ),
        "read as it shows, its newest message in view"
    );
    assert!(app.state.can_write(), "Discord DMs don't need Matrix trust");
    assert!(!app.state.lists_members(), "a DM lists no members");
    app.dispatch(Action::SelectRoom("discord:@me:31".into()));
    assert!(app.state.lists_members(), "a group DM does");
}

#[test]
fn discord_friends_are_listed_and_messaged() {
    use icebreak_discord_api::service::{Conversation, Friend, Snapshot, Status};
    use icebreak_discord_proto::member_list::Presence as Discord;
    let friend = |id: &str, name: &str, presence| Friend {
        tag: None,
        decoration: None,
        user_id: id.into(),
        name: name.into(),
        avatar: format!("{id}.png"),
        nickname: None,
        since: None,
        presence,
        activity: None,
        activities: Default::default(),
        style: None,
    };
    let snapshot = |dms: &[(&str, &str)]| Snapshot {
        status: Status::Online,
        user_id: Some("1".into()),
        friends: vec!["2".into(), "3".into()].into(),
        friend_list: vec![
            Friend {
                tag: None,
                decoration: None,
                activity: Some("making tea".into()),
                activities: Default::default(),
                // Friends since 2026-09-01, in milliseconds.
                since: Some(1_788_253_200_000),
                ..friend("2", "Ann", Some(Discord::Idle))
            },
            friend("3", "Bob", None),
        ]
        .into(),
        conversations: dms
            .iter()
            .map(|(id, person)| Conversation {
                id: (*id).into(),
                name: "DM".into(),
                person: Some((*person).into()),
                people: 2,
                ..Default::default()
            })
            .map(Arc::new)
            .collect(),
        ..Default::default()
    };
    let mut app = new_application();
    let effects = app.apply(discord_event(snapshot(&[("30", "2")])));
    assert_eq!(app.state.dm_screen, Some(DmScreen::Friends));
    assert_eq!(app.state.selected, None);
    assert!(
        app.state
            .rooms
            .iter()
            .any(|room| room.id == "discord:@me:30")
    );
    assert_eq!(
        app.state.discord().friends[0],
        icebreak_model::chat::Friend {
            tag: None,
            decoration: None,
            id: "2".into(),
            name: "Ann".into(),
            nickname: None,
            avatar: Some("2.png".into()),
            presence: Some(icebreak_model::chat::Presence::Idle),
            activity: Some("making tea".into()),
            activities: Default::default(),
            since: Some(1_788_253_200_000),
            style: None,
        }
    );
    assert!(
        !effects.iter().any(|effect| matches!(
            effect,
            Effect::Backend(Command::Media(MediaCommand::Pictures(urls))) if urls.iter().any(|url| url == "3.png")
        )),
        "off-screen list avatars wait for the UI"
    );
    assert!(matches!(
        app.dispatch(Action::LoadPictures(vec!["3.png".into()])).as_slice(),
        [Effect::Backend(Command::Media(MediaCommand::Pictures(urls)))] if urls == &["3.png"]
    ));

    // With no conversation open, a friend's menu is Discord's in full,
    // whether or not they have a DM.
    for friend in ["2", "3"] {
        assert_eq!(
            app.state.person_choices(friend),
            [
                MenuChoice::Profile,
                MenuChoice::Message,
                MenuChoice::Call,
                MenuChoice::AddNote,
                MenuChoice::AddNickname,
                MenuChoice::Unfriend,
                MenuChoice::Ignore,
                MenuChoice::Block,
                MenuChoice::CopyId
            ]
        );
    }

    // A friend with a DM opens it; one without has it started.
    app.dispatch(Action::MessagePerson("2".into()));
    app.apply(discord_event(snapshot(&[("30", "2")])));
    assert_eq!(app.state.selected.as_deref(), Some("discord:@me:30"));
    assert_eq!(app.state.dm_screen, None);
    app.dispatch(Action::Overlay(OverlayAction::OpenDmScreen(
        DmScreen::Friends,
    )));
    assert!(matches!(
        app.dispatch(Action::MessagePerson("3".into())).as_slice(),
        [Effect::Backend(Command::People(PeopleCommand::StartDm { id, discord: true }))] if id == "3"
    ));
    app.apply(Event::People(PeopleEvent::DmStarted(Ok(
        "discord:@me:31".into()
    ))));
    app.apply(discord_event(snapshot(&[("30", "2"), ("31", "3")])));
    assert_eq!(app.state.selected.as_deref(), Some("discord:@me:31"));
    assert!(
        app.dispatch(Action::MessagePerson("9".into())).is_empty(),
        "only friends"
    );

    // A DM that couldn't start says why.
    app.dispatch(Action::Overlay(OverlayAction::OpenDmScreen(
        DmScreen::Friends,
    )));
    app.apply(discord_event(snapshot(&[])));
    app.dispatch(Action::MessagePerson("2".into()));
    app.apply(Event::People(PeopleEvent::DmStarted(Err(
        "Could not start the DM".into(),
    ))));
    assert_eq!(app.state.notice.as_deref(), Some("Could not start the DM"));
}

#[test]
fn discord_message_requests_are_answered_not_written_to() {
    use icebreak_discord_api::service::{Conversation, Snapshot, Status};
    let snapshot = |request: bool| Snapshot {
        status: Status::Online,
        conversations: vec![Arc::new(Conversation {
            id: "40".into(),
            name: "Erin".into(),
            people: 2,
            request,
            unread: true,
            ..Default::default()
        })],
        ..Default::default()
    };
    let mut app = new_application();
    app.apply(discord_event(snapshot(true)));
    assert_eq!(app.state.selected, None, "a request opens only when chosen");
    let room = &app.state.rooms[0];
    assert!(room.request && room.read_only && room.category == discord::REQUESTS);
    app.dispatch(Action::SelectRoom("discord:@me:40".into()));
    app.apply(Event::Room(RoomEvent::Timeline {
        room: "discord:@me:40".into(),
        messages: timeline(vec![]),
    }));
    assert!(!app.state.can_write(), "replying waits for accepting");
    let answer = |room: &str, accept| Action::AnswerRequest {
        room: room.into(),
        accept,
    };
    assert!(app.dispatch(answer("discord:@me:41", true)).is_empty());
    let effects = app.dispatch(answer("discord:@me:40", true));
    assert!(matches!(
        effects.as_slice(),
        [Effect::Backend(Command::People(PeopleCommand::AnswerRequest { room, accept: true }))] if room == "discord:@me:40"
    ));
    app.apply(discord_event(snapshot(false)));
    assert!(app.state.can_write(), "an accepted request is a DM");
    assert!(
        app.dispatch(answer("discord:@me:40", false)).is_empty(),
        "only requests are answered"
    );
}

#[test]
fn fluxer_writes_use_the_fluxer_connection_without_bypassing_matrix_trust() {
    let mut app = connected();
    let mut room = preview_room("f:@me:account.72", "Rune", true, 2);
    room.encrypted = false;
    room.reacts = icebreak_model::chat::Reacts::None;
    app.state.primary_mut().trusted = false;
    assert!(!app.state.writable(&room));
    app.apply(
        ViewBuilder::new(Network::Fluxer)
            .rooms([room.clone()])
            .event(),
    );
    assert!(app.state.writable(&room));
    assert_eq!(
        app.state.reactable(&room),
        icebreak_model::chat::Reacts::None
    );
    assert!(!app.state.writable(&preview_room("dm", "Matrix", true, 2)));
    room.read_only = true;
    assert!(!app.state.writable(&room));
}
