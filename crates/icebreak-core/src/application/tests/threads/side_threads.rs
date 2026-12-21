use super::*;
use icebreak_model::chat::{Attachment, OutgoingFile, Placement};

#[test]
fn a_side_thread_only_acknowledges_its_visible_newest_message() {
    let mut app = connected();
    let room = "discord:10:22";
    app.state.rooms.push(Arc::new(ChatRoom {
        id: room.into(),
        network: Network::Discord,
        unread: 1,
        ..(*app.state.rooms[0]).clone()
    }));
    app.state.aside = Some(icebreak_app_state::state::aside::Aside {
        room: room.into(),
        ready: true,
        messages: Arc::new(timeline(vec![
            message("d:10", false),
            message("d:11", false),
        ])),
        ..Default::default()
    });
    let report = |at_end| {
        Action::Overlay(OverlayAction::VisibleMessages {
            room: room.into(),
            items: vec!["d:10".into(), "d:11".into()],
            at_end,
        })
    };
    let marks = |effect: &Effect| matches!(effect, Effect::Backend(Command::Room(RoomCommand::MarkRead { room: marked, .. })) if marked == room);
    assert!(!app.dispatch(report(false)).iter().any(marks));
    assert!(!app.mark_aside_read().iter().any(marks));
    assert!(app.dispatch(report(true)).iter().any(marks));
    app.apply(Event::Room(RoomEvent::Timeline {
        room: room.into(),
        messages: timeline(vec![
            message("d:10", false),
            message("d:11", false),
            message("d:12", false),
        ]),
    }));
    assert!(app.mark_aside_read().is_empty());
    // The newest message gone, the one before it is the bottom, and reads
    // what the gateway knows as newest.
    app.apply(Event::Room(RoomEvent::Timeline {
        room: room.into(),
        messages: timeline(vec![message("d:10", false), message("d:11", false)]),
    }));
    assert!(app.dispatch(report(true)).iter().any(marks));
}

#[test]
fn discord_threads_open_once_listed() {
    use icebreak_discord_api::service::{Snapshot, Status};
    use icebreak_discord_proto::ready::{Channel, Server, Thread};
    let snapshot = |threads: &[&str], joined: &[&str], viewing: Option<&str>| Snapshot {
        status: Status::Online,
        servers: vec![MarkedServer::from(Server {
            id: "10".into(),
            name: "Test".into(),
            text_channels: vec![Channel {
                id: "21".into(),
                name: "general".into(),
                ..Default::default()
            }],
            threads: threads
                .iter()
                .map(|id| Channel {
                    id: (*id).into(),
                    name: "Plans".into(),
                    parent: Some("21".into()),
                    thread: Some(Box::new(Thread {
                        joined: joined.contains(id),
                        ..Default::default()
                    })),
                    ..Default::default()
                })
                .collect::<Vec<_>>()
                .into(),
            ..Default::default()
        })],
        viewing: viewing.into_iter().map(Into::into).collect(),
        ..Default::default()
    };
    let mut app = connected();
    app.apply(discord_event(snapshot(&[], &[], None)));
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server("discord:10".into()),
    )));
    app.dispatch(Action::SelectRoom("discord:10:21".into()));
    // A thread this account isn't in isn't listed: Icebreak asks for it.
    let effects = app.dispatch(Action::Open("discord:10:30".into()));
    assert!(matches!(
        effects.as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::OpenThread { room, beside: false }))]
            if room == "discord:10:30"
    ));
    app.apply(Event::Room(RoomEvent::ThreadOpened {
        room: "discord:10:30".into(),
        result: Ok(()),
    }));
    let effects = app.apply(discord_event(snapshot(&["30"], &[], Some("30"))));
    assert_eq!(app.state.selected.as_deref(), Some("discord:10:30"));
    assert!(effects.iter().any(
        |effect| matches!(effect, Effect::Backend(Command::Room(RoomCommand::Open(id))) if id == "discord:10:30")
    ));
    let thread = app.state.selected_room().unwrap();
    assert_eq!(thread.parent.as_deref(), Some("discord:10:21"));
    // Its menu has no channel's notifications, invites or managing, and
    // joins it.
    let choices = app.menu_choices("discord:10:30");
    assert_eq!(
        choices,
        [
            MenuChoice::JoinThread,
            MenuChoice::AddFavorite,
            MenuChoice::CopyLink,
            MenuChoice::CopyId
        ]
    );
    let join = |join| {
        Action::Place(PlaceAction::JoinThread {
            room: "discord:10:30".into(),
            join,
            location: "Context Menu",
        })
    };
    assert!(matches!(
        app.dispatch(join(true)).as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::JoinThread {
            room,
            join: true,
            location: "Context Menu",
        }))] if room == "discord:10:30"
    ));
    // Its header's More menu offers the same, less marking it read.
    assert_eq!(
        app.thread_more_choices("discord:10:30"),
        [
            MenuChoice::JoinThread,
            MenuChoice::AddFavorite,
            MenuChoice::CopyLink,
            MenuChoice::CopyId
        ]
    );
    assert!(app.dispatch(join(false)).is_empty(), "it isn't in it");

    // One Discord won't give says why, and doesn't open later.
    app.dispatch(Action::Open("discord:10:31".into()));
    app.apply(Event::Room(RoomEvent::ThreadOpened {
        room: "discord:10:31".into(),
        result: Err("Couldn't open the thread: Missing Access".into()),
    }));
    assert_eq!(
        app.state.notice.as_deref(),
        Some("Couldn't open the thread: Missing Access")
    );
    app.apply(discord_event(snapshot(&["30", "31"], &["31"], Some("30"))));
    assert!(
        app.state
            .rooms
            .iter()
            .any(|room| room.id == "discord:10:31")
    );
    assert_eq!(app.state.selected.as_deref(), Some("discord:10:30"));
    // One it's in, it leaves.
    let choices = app.menu_choices("discord:10:31");
    assert!(choices.contains(&MenuChoice::LeaveThread));
    assert!(!choices.contains(&MenuChoice::JoinThread));
}

#[test]
fn discord_threads_show_beside_their_channel() {
    use icebreak_discord_api::service::{Snapshot, Status};
    use icebreak_discord_proto::ready::{Channel, Server, Thread};
    let snapshot = |threads: &[&str], viewing: &[&str]| Snapshot {
        status: Status::Online,
        servers: vec![MarkedServer::from(Server {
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
            threads: threads
                .iter()
                .map(|id| Channel {
                    id: (*id).into(),
                    name: "Plans".into(),
                    parent: Some("21".into()),
                    thread: Some(Box::new(Thread {
                        joined: *id == "30",
                        ..Default::default()
                    })),
                    ..Default::default()
                })
                .collect::<Vec<_>>()
                .into(),
            ..Default::default()
        })],
        viewing: viewing.iter().map(|id| (*id).into()).collect(),
        ..Default::default()
    };
    let mut app = connected();
    app.apply(discord_event(snapshot(&["30"], &[])));
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server("discord:10".into()),
    )));
    app.dispatch(Action::SelectRoom("discord:10:21".into()));
    let effects = app.dispatch(Action::OpenAside("discord:10:30".into()));
    assert!(matches!(
        effects.as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::Aside(Some(room))))] if room == "discord:10:30"
    ));
    app.apply(Event::Room(RoomEvent::Timeline {
        room: "discord:10:30".into(),
        messages: timeline(vec![ChatMessage {
            item: "d:5".into(),
            body: "Saturday?".into(),
            attachments: vec![Attachment {
                name: "map.png".into(),
                size: None,
                image: true,
                dimensions: None,
                preview: None,
                preview_failed: false,
                placement: Placement::Message,
                from_embed: false,
                gif: None,
                spoiler: false,
                video: false,
                audio: false,
                url: None,
                description: None,
            }],
            can_react: true,
            can_reply: true,
            ..Default::default()
        }]),
    }));
    let aside = app.state.aside.as_ref().unwrap();
    assert!(aside.ready && aside.messages.len() == 1);
    assert_eq!(app.state.selected.as_deref(), Some("discord:10:21"));

    // Its images open from the thread, and show once they come from there.
    let effects = app.dispatch(Action::ViewImage {
        item: "d:5".into(),
        index: 0,
    });
    assert!(matches!(
        effects.as_slice(),
        [Effect::Backend(Command::Media(MediaCommand::ViewImage { room, .. }))] if room == "discord:10:30"
    ));
    app.apply(Event::Media(MediaEvent::Image {
        request: 1,
        room: "discord:10:30".into(),
        item: "d:5".into(),
        index: 0,
        picture: Err("gone"),
    }));
    assert_eq!(
        app.state.viewer.as_ref().unwrap().pictures[&0],
        Some(Err("gone"))
    );
    app.dispatch(Action::CloseImage);

    // Its messages act in the thread, and its composer writes there.
    let effects = app.dispatch(Action::React {
        item: "d:5".into(),
        key: "👍".into(),
    });
    assert!(matches!(
        effects.as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::React { room, .. }))] if room == "discord:10:30"
    ));
    app.dispatch(Action::Reply("d:5".into()));
    assert!(matches!(
        app.state.compose.get("discord:10:30"),
        Some(Compose::Reply { item, .. }) if item == "d:5"
    ));
    assert!(
        app.state.compose().is_none(),
        "the channel's composer stays"
    );
    app.dispatch(Action::SetAsideDraft("Yes".into()));
    let effects = app.dispatch(Action::SendAside);
    assert!(matches!(
        effects.as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::Send { room, body, reply: Some(reply), .. }))]
            if room == "discord:10:30" && body == "Yes" && reply == "d:5"
    ));
    app.apply(Event::Room(RoomEvent::SendResult {
        room: "discord:10:30".into(),
        body: "Yes".into(),
        result: Ok(()),
    }));

    // Files go with its next message, not the channel's.
    let folder = tempfile::tempdir().unwrap();
    let file = |name: &str| {
        let path = folder.path().join(name);
        std::fs::write(&path, b"png").unwrap();
        path
    };
    let (picture, notes) = (file("map.png"), file("notes.txt"));
    assert!(app.state.aside_can_attach());
    app.dispatch(Action::StageAside(vec![picture.clone(), notes]));
    assert!(
        app.state.staged().is_empty(),
        "the channel's composer stays"
    );
    assert_eq!(app.state.aside_staged().len(), 2);
    app.dispatch(Action::ToggleAsideSpoiler(0));
    app.dispatch(Action::UnstageAside(1));
    assert!(app.state.can_send_in("discord:10:30"), "files alone send");
    let effects = app.dispatch(Action::SendAside);
    assert!(matches!(
        effects.as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::Send { room, files, .. }))]
            if room == "discord:10:30"
                && matches!(files.as_slice(), [OutgoingFile { path, spoiler: true, .. }] if *path == picture)
    ));
    app.apply(Event::Room(RoomEvent::SendResult {
        room: "discord:10:30".into(),
        body: String::new(),
        result: Ok(()),
    }));
    assert!(app.state.aside_staged().is_empty(), "sent with the message");

    // Expanding it shows it in place of its channel. The check for new
    // pictures mustn't hold on to the closed side panel's timeline.
    let rows = Arc::downgrade(&app.state.aside.as_ref().unwrap().messages);
    let effects = app.dispatch(Action::ExpandAside);
    assert!(rows.upgrade().is_none());
    assert!(app.state.aside.is_none());
    assert_eq!(app.state.selected.as_deref(), Some("discord:10:30"));
    assert!(matches!(
        effects.as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::Aside(None))), .., Effect::Backend(Command::Room(RoomCommand::Open(room)))]
            if room == "discord:10:30"
    ));

    // One that isn't listed shows once Discord gives it, and goes with
    // its channel.
    app.dispatch(Action::SelectRoom("discord:10:21".into()));
    let effects = app.dispatch(Action::OpenAside("discord:10:31".into()));
    assert!(matches!(
        effects.as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::OpenThread { room, beside: true }))]
            if room == "discord:10:31"
    ));
    let effects = app.apply(discord_event(snapshot(&["30", "31"], &["21", "31"])));
    assert!(effects.iter().any(|effect| matches!(
        effect,
        Effect::Backend(Command::Room(RoomCommand::Aside(Some(room)))) if room == "discord:10:31"
    )));
    let effects = app.dispatch(Action::SelectRoom("discord:10:22".into()));
    assert!(matches!(
        effects.first(),
        Some(Effect::Backend(Command::Room(RoomCommand::Aside(None))))
    ));
    assert!(app.state.aside.is_none());
}
