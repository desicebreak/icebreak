use super::*;

/// `server` with the marks `marks` names for its channels by id, and
/// the defaults for the rest.
pub(super) fn marked(server: Server, marks: &[(&str, ChannelMarks)]) -> MarkedServer {
    MarkedServer::marked(server, ServerMarks::default(), |channel| {
        marks
            .iter()
            .find(|(id, _)| *id == channel.id)
            .map_or_else(ChannelMarks::default, |(_, marks)| *marks)
    })
}

/// `server` with `threads` and their marks.
pub(super) fn with_threads(
    mut server: Server,
    threads: Vec<(Channel, ChannelMarks)>,
) -> MarkedServer {
    let marks: Vec<(String, ChannelMarks)> = threads
        .iter()
        .map(|(thread, marks)| (thread.id.clone(), *marks))
        .collect();
    server.threads = Arc::new(threads.into_iter().map(|(thread, _)| thread).collect());
    let marks: Vec<(&str, ChannelMarks)> = marks
        .iter()
        .map(|(id, marks)| (id.as_str(), *marks))
        .collect();
    marked(server, &marks)
}

#[test]
fn lists_channels_by_category() {
    let channel = |id: &str, parent: Option<&str>, position| Channel {
        id: id.into(),
        name: id.into(),
        parent: parent.map(Into::into),
        position,
        ..Default::default()
    };
    let server = Server {
        id: "10".into(),
        text_channels: vec![
            channel("21", None, 5),
            channel("22", Some("2"), 0),
            channel("23", Some("1"), 0),
        ],
        voice_channels: vec![channel("31", Some("1"), 0), channel("32", None, 0)],
        categories: [("1", "Talk", 1), ("2", "Games", 2)]
            .map(|(id, name, position)| {
                let category = icebreak_discord_proto::ready::Category {
                    name: name.into(),
                    position,
                    ..Default::default()
                };
                (id.to_owned(), category)
            })
            .into_iter()
            .collect::<std::collections::HashMap<_, _>>()
            .into(),
        ..Default::default()
    };
    let snapshot = Snapshot {
        servers: vec![MarkedServer::from(server)],
        ..Default::default()
    };
    let (rooms, _) = index(&snapshot, false);
    let listed: Vec<_> = rooms
        .iter()
        .map(|room| (room.name.as_str(), room.category.as_str()))
        .collect();
    assert_eq!(
        listed,
        [
            ("21", ""),
            ("32", ""),
            ("23", "Talk"),
            ("31", "Talk"),
            ("22", "Games")
        ]
    );
}

#[test]
fn lists_threads_under_their_channel() {
    let thread = |id: &str, parent: &str, joined, archived, access| {
        let thread = Channel {
            id: id.into(),
            name: format!("thread {id}"),
            parent: Some(parent.into()),
            thread: Some(Box::new(icebreak_discord_proto::ready::Thread {
                joined,
                archived,
                ..Default::default()
            })),
            ..Default::default()
        };
        let marks = ChannelMarks {
            access,
            unread: true,
            ..Default::default()
        };
        (thread, marks)
    };
    let channel = |id: &str| Channel {
        id: id.into(),
        name: id.into(),
        parent: Some("1".into()),
        ..Default::default()
    };
    let server = Server {
        id: "10".into(),
        text_channels: vec![channel("21"), channel("22")],
        categories: Arc::new(
            [(
                "1".to_owned(),
                icebreak_discord_proto::ready::Category {
                    name: "Talk".into(),
                    ..Default::default()
                },
            )]
            .into(),
        ),
        ..Default::default()
    };
    let server = with_threads(
        server,
        vec![
            thread("44", "21", true, false, Access::Join),
            // Archived, not joined, or hidden, it doesn't list.
            thread("43", "21", true, true, Access::Join),
            thread("42", "22", false, false, Access::Join),
            thread("41", "22", true, false, Access::Hidden),
            thread("40", "22", true, false, Access::Locked),
        ],
    );
    let first = Snapshot {
        servers: vec![server],
        ..Default::default()
    };
    let listed = |rooms: &[Arc<ChatRoom>]| -> Vec<(String, Option<String>, bool)> {
        rooms
            .iter()
            .map(|room| (room.name.clone(), room.parent.clone(), room.read_only))
            .collect()
    };
    let parent = |id: &str| Some(room_id("10", id));
    let (rooms, servers) = index(&first, false);
    assert_eq!(
        listed(&rooms),
        [
            ("21".into(), None, false),
            ("thread 44".into(), parent("21"), false),
            ("22".into(), None, false),
            ("thread 40".into(), parent("22"), true),
        ]
    );
    assert_eq!(rooms[1].category, "Talk");
    assert!(rooms[1].unread > 0);
    assert_eq!(servers[0].channels.len(), 4);
    // The thread on screen lists while it shows, joined or not.
    let viewing = Snapshot {
        viewing: vec!["42".into()],
        ..first.clone()
    };
    let mut kept = Index::default();
    let (mut rooms, mut servers) = (Vec::new(), Vec::new());
    kept.update_into(&first, false, &mut rooms, &mut servers);
    kept.update_into(&viewing, false, &mut rooms, &mut servers);
    assert_eq!(rooms[3].name, "thread 42");
    // A channel's second thread is in it too, not in its first.
    assert_eq!(
        (rooms[4].name.as_str(), rooms[4].parent.clone()),
        ("thread 40", parent("22"))
    );
    assert!((rooms, servers) == index(&viewing, false));
}

#[test]
fn a_quiet_thread_lists_only_while_unread_mentioned_or_on_screen() {
    let thread = |id: &str, unread, muted, mentions| {
        let thread = Channel {
            id: id.into(),
            name: format!("thread {id}"),
            parent: Some("21".into()),
            thread: Some(Box::new(icebreak_discord_proto::ready::Thread {
                joined: true,
                ..Default::default()
            })),
            ..Default::default()
        };
        let marks = ChannelMarks {
            unread,
            muted,
            mentions,
            quiet: id != "45",
            ..Default::default()
        };
        (thread, marks)
    };
    let server = Server {
        id: "10".into(),
        text_channels: vec![Channel {
            id: "21".into(),
            name: "21".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let server = with_threads(
        server,
        vec![
            // Not quiet yet.
            thread("45", false, false, 0),
            // Quiet: unread, or mentioning this account even when muted.
            thread("44", true, false, 0),
            thread("43", true, true, 1),
            // Quiet and read, or unread but muted, it doesn't list.
            thread("42", false, false, 0),
            thread("41", true, true, 0),
        ],
    );
    let snapshot = Snapshot {
        servers: vec![server],
        ..Default::default()
    };
    let names = |snapshot: &Snapshot| -> Vec<String> {
        index(snapshot, false)
            .0
            .into_iter()
            .map(|room| room.name.clone())
            .collect()
    };
    assert_eq!(
        names(&snapshot),
        ["21", "thread 45", "thread 44", "thread 43"]
    );
    // The thread on screen lists while it shows.
    let viewing = Snapshot {
        viewing: vec!["42".into()],
        ..snapshot
    };
    assert_eq!(
        names(&viewing),
        ["21", "thread 45", "thread 44", "thread 43", "thread 42"]
    );
}

#[test]
fn a_kept_index_lists_what_a_new_one_would() {
    let channel = |id: &str| Channel {
        id: id.into(),
        name: id.into(),
        ..Default::default()
    };
    let server = |id: &str, text: &str, voice: &str| {
        MarkedServer::from(Server {
            id: id.into(),
            name: id.into(),
            text_channels: vec![channel(text)],
            voice_channels: vec![channel(voice)],
            ..Default::default()
        })
    };
    let ann = icebreak_discord_api::service::VoiceMember {
        joined: None,
        user_id: "2".into(),
        name: "Ann".into(),
        avatar: "ann.png".into(),
        muted: false,
        deafened: false,
        streaming: false,
        video: false,
        elsewhere: false,
        server_muted: false,
        speaking_blocked: false,
        server_deafened: false,
        style: None,
        tag: None,
    };
    let first = Snapshot {
        servers: vec![server("10", "11", "12"), server("20", "21", "22")],
        ..Default::default()
    };
    let unread = marked(
        (*first.servers[1].server).clone(),
        &[(
            "21",
            ChannelMarks {
                unread: true,
                ..Default::default()
            },
        )],
    );
    let changes = [
        // Someone joins a voice channel.
        Snapshot {
            voice: [("12".to_owned(), vec![ann.clone()])].into(),
            ..first.clone()
        },
        // The member list on screen counts its readers.
        Snapshot {
            voice: [("12".to_owned(), vec![ann])].into(),
            listed: Some(("21".into(), 7)),
            ..first.clone()
        },
        // One server changes; another is gone.
        Snapshot {
            servers: vec![unread],
            ..first.clone()
        },
        // The servers go into a folder, unchanged themselves.
        Snapshot {
            folders: Arc::from([icebreak_discord_proto::settings::Folder {
                id: "7".into(),
                name: Some("Games".into()),
                color: Some(0x5865f2),
                servers: vec!["10".into(), "20".into()],
            }]),
            ..first.clone()
        },
        first.clone(),
    ];
    let mut kept = Index::default();
    let (mut rooms, mut servers) = (Vec::new(), Vec::new());
    kept.update_into(&first, false, &mut rooms, &mut servers);
    for snapshot in &changes {
        kept.update_into(snapshot, false, &mut rooms, &mut servers);
        let (new_rooms, new_servers) = index(snapshot, false);
        assert!(rooms == new_rooms && servers == new_servers);
        let folders: Vec<_> = servers
            .iter()
            .map(|server| server.folder.as_ref().map(|folder| folder.id.as_str()))
            .collect();
        let foldered = !snapshot.folders.is_empty();
        assert_eq!(
            folders,
            [foldered.then_some("discord-folder:7"); 2][..servers.len()]
        );
    }
    assert_eq!(rooms.len(), 4);
}

#[test]
fn rooms_that_stay_the_same_stay_shared() {
    let channel = |id: &str| Channel {
        id: id.into(),
        name: id.into(),
        ..Default::default()
    };
    let first = Snapshot {
        servers: vec![MarkedServer::from(Server {
            id: "10".into(),
            text_channels: vec![channel("11"), channel("12")],
            ..Default::default()
        })],
        ..Default::default()
    };
    let mut kept = Index::default();
    let (mut rooms, mut servers) = (Vec::new(), Vec::new());
    assert!(kept.update_into(&first, false, &mut rooms, &mut servers));
    let shared = |rooms: &[Arc<ChatRoom>], servers: &[Arc<ChatServer>], kept: &Index| {
        rooms
            .iter()
            .zip(kept.rooms())
            .all(|(a, b)| Arc::ptr_eq(a, b))
            && servers
                .iter()
                .zip(kept.servers())
                .all(|(a, b)| Arc::ptr_eq(a, b))
    };
    assert!(shared(&rooms, &servers, &kept));
    assert!(!kept.update_into(&first, false, &mut rooms, &mut servers));
    // One channel turns unread: only the server's marks change, its
    // rooms are made again, and only that one is new.
    let before = rooms.clone();
    let mut unread = first.servers[0].clone();
    Arc::make_mut(&mut unread.marks)
        .channel_mut(&unread.server, "11")
        .unwrap()
        .unread = true;
    let next = Snapshot {
        servers: vec![unread],
        ..first.clone()
    };
    assert!(kept.update_into(&next, false, &mut rooms, &mut servers));
    assert_eq!(rooms[0].unread, 1);
    assert!(!Arc::ptr_eq(&rooms[0], &before[0]));
    assert!(Arc::ptr_eq(&rooms[1], &before[1]));
    assert!(shared(&rooms, &servers, &kept));
}
