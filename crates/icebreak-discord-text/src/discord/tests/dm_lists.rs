use super::*;
use icebreak_model::capability::Capability;

#[test]
fn dms_that_stay_the_same_stay_shared() {
    let dm = |id: &str| {
        Arc::new(Conversation {
            id: id.into(),
            name: id.into(),
            people: 2,
            ..Default::default()
        })
    };
    let first = Snapshot {
        conversations: vec![dm("20"), dm("30")],
        ..Default::default()
    };
    let mut kept = Index::default();
    let (mut rooms, mut servers) = (Vec::new(), Vec::new());
    assert!(kept.update_into(&first, false, &mut rooms, &mut servers));
    let before = rooms.clone();
    assert!(!kept.update_into(&first, false, &mut rooms, &mut servers));

    // A message comes to one: only its room is new, and it goes first.
    let unread = Arc::new(Conversation {
        unread: true,
        ..(*first.conversations[1]).clone()
    });
    let next = Snapshot {
        conversations: vec![unread, first.conversations[0].clone()],
        ..Default::default()
    };
    assert!(kept.update_into(&next, false, &mut rooms, &mut servers));
    assert_eq!(
        (rooms[0].id.as_str(), rooms[0].unread),
        ("discord:@me:30", 1)
    );
    assert!(Arc::ptr_eq(&rooms[1], &before[0]));

    // Someone joining one's call makes its room again; a DM closed is
    // forgotten.
    let mut call = Snapshot {
        conversations: vec![next.conversations[1].clone()],
        ..Default::default()
    };
    call.voice.insert(
        "20".into(),
        vec![VoiceMember {
            joined: None,
            user_id: "2".into(),
            name: "Ann".into(),
            avatar: String::new(),
            muted: false,
            deafened: false,
            server_muted: false,
            speaking_blocked: false,
            server_deafened: false,
            streaming: false,
            video: false,
            elsewhere: false,
            style: None,
            tag: None,
        }],
    );
    assert!(kept.update_into(&call, false, &mut rooms, &mut servers));
    assert_eq!(rooms.len(), 1);
    assert_eq!(rooms[0].people.len(), 1);
    assert_eq!(kept.dm_sources.len(), 1);
}

#[test]
fn reacting_follows_add_reactions_rather_than_sending() {
    use icebreak_discord_proto::ready::{
        Overwrite, Thread, Timeout,
        permission::{
            ADD_REACTIONS, READ_MESSAGE_HISTORY, SEND_MESSAGES, SEND_MESSAGES_IN_THREADS,
            VIEW_CHANNEL,
        },
    };
    let reader = VIEW_CHANNEL | READ_MESSAGE_HISTORY | ADD_REACTIONS;
    let everyone = |allow, deny| Overwrite {
        id: "10".into(),
        member: false,
        allow,
        deny,
    };
    let channel = |overwrites| Channel {
        id: "21".into(),
        overwrites: std::sync::Arc::new(overwrites),
        ..Default::default()
    };
    let server = |my_timeout| {
        marked(
            Server {
                id: "10".into(),
                roles: HashMap::from([("10".to_owned(), reader)]).into(),
                my_timeout,
                ..Default::default()
            },
            &[],
        )
    };
    let timed_out = server(Some(Timeout {
        user: "1".into(),
        until: u64::MAX,
    }));
    let server = server(None);
    // An announcement channel: nobody sends, everyone reacts.
    let announcements = channel(vec![]);
    assert!(!server.may_send(&announcements, "1", &[]));
    assert_eq!(reacts(&server, &announcements, "1"), Reacts::Any);
    let no_reactions = channel(vec![everyone(SEND_MESSAGES, ADD_REACTIONS)]);
    assert_eq!(
        reacts(&server, &no_reactions, "1"),
        Reacts::Existing,
        "adding to a reaction there needs no Add Reactions"
    );
    let archived = |locked| Channel {
        thread: Some(Box::new(Thread {
            archived: true,
            locked,
            ..Default::default()
        })),
        ..channel(vec![everyone(SEND_MESSAGES | SEND_MESSAGES_IN_THREADS, 0)])
    };
    assert_eq!(reacts(&server, &archived(false), "1"), Reacts::Any);
    assert_eq!(
        reacts(&server, &archived(true), "1"),
        Reacts::None,
        "an archived thread that's locked takes none"
    );
    assert_eq!(
        reacts(&timed_out, &announcements, "1"),
        Reacts::None,
        "a timeout takes reacting away"
    );
    let no_history = channel(vec![everyone(
        SEND_MESSAGES | ADD_REACTIONS,
        READ_MESSAGE_HISTORY,
    )]);
    assert_eq!(
        reacts(&server, &no_history, "1"),
        Reacts::None,
        "reacting requires Read Message History"
    );
}

#[test]
fn a_busy_voice_channel_counts_from_when_its_call_started() {
    let channel = |id: &str| Channel {
        id: id.into(),
        name: id.into(),
        ..Default::default()
    };
    let ann = icebreak_discord_api::service::VoiceMember {
        joined: None,
        user_id: "2".into(),
        name: "Ann".into(),
        avatar: String::new(),
        muted: false,
        deafened: false,
        server_muted: false,
        speaking_blocked: false,
        server_deafened: false,
        streaming: false,
        video: false,
        elsewhere: false,
        style: None,
        tag: None,
    };
    let snapshot = Snapshot {
        servers: vec![MarkedServer::marked(
            Server {
                id: "10".into(),
                name: "Test".into(),
                voice_channels: vec![channel("11"), channel("12")],
                ..Default::default()
            },
            ServerMarks::default(),
            |_| ChannelMarks {
                access: Access::Join,
                ..Default::default()
            },
        )],
        voice: [("11".to_owned(), vec![ann])].into(),
        // Discord's word that 12's call ended hasn't come yet.
        voice_started: Arc::new([("11".to_owned(), 100), ("12".to_owned(), 50)].into()),
        ..Default::default()
    };
    let mut kept = Index::default();
    kept.update(&snapshot, false);
    let started = |kept: &Index| {
        kept.rooms()
            .map(|room| room.voice_started)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        started(&kept),
        [Some(100), None],
        "an empty channel has none"
    );

    // A new start time alone makes the server's rooms again.
    let restarted = Snapshot {
        voice_started: Arc::new([("11".to_owned(), 200)].into()),
        ..snapshot.clone()
    };
    kept.update(&restarted, false);
    assert_eq!(started(&kept), [Some(200), None]);
}

#[test]
fn lists_channels_under_their_server() {
    let channel = |id: &str| Channel {
        id: id.into(),
        name: id.into(),
        ..Default::default()
    };
    let access = |access| ChannelMarks {
        access,
        ..Default::default()
    };
    let snapshot = Snapshot {
        servers: vec![MarkedServer::marked(
            Server {
                id: "10".into(),
                name: "Test".into(),
                text_channels: vec![channel("21"), channel("22"), channel("23")],
                voice_channels: vec![channel("11"), channel("12"), channel("13")],
                icon: Some("icon.png".into()),
                ..Default::default()
            },
            ServerMarks::default(),
            // Each server's second channel is locked, its third hidden.
            |channel| match &channel.id[1..] {
                "2" => access(Access::Locked),
                "3" => access(Access::Hidden),
                _ => access(Access::Join),
            },
        )],
        voice: [
            (
                "11".to_owned(),
                vec![icebreak_discord_api::service::VoiceMember {
                    joined: None,
                    user_id: "2".into(),
                    name: "Ann".into(),
                    avatar: "ann.png".into(),
                    muted: true,
                    deafened: false,
                    streaming: true,
                    video: false,
                    elsewhere: false,
                    server_muted: false,
                    speaking_blocked: false,
                    server_deafened: false,
                    style: None,
                    tag: None,
                }],
            ),
            // Discord sends who is in a hidden voice channel too.
            (
                "13".to_owned(),
                vec![icebreak_discord_api::service::VoiceMember {
                    joined: None,
                    user_id: "3".into(),
                    name: "Bea".into(),
                    avatar: "bea.png".into(),
                    muted: false,
                    deafened: true,
                    streaming: false,
                    video: false,
                    elsewhere: false,
                    server_muted: false,
                    speaking_blocked: false,
                    server_deafened: false,
                    style: None,
                    tag: None,
                }],
            ),
        ]
        .into(),
        ..Default::default()
    };
    let snapshot = Snapshot {
        listed: Some(("21".into(), 4)),
        ..snapshot
    };
    let (rooms, servers) = index(&snapshot, false);
    assert_eq!(
        (rooms[0].members, rooms[1].members),
        (4, 0),
        "a listed text channel counts its readers"
    );
    assert_eq!(rooms[0].id, "discord:10:21");
    assert!(rooms.iter().all(|room| room.network == Network::Discord));
    assert!(
        rooms[0].capabilities.contains(Capability::Categories)
            && rooms[0].capabilities.contains(Capability::Forward)
    );
    assert_eq!(
        rooms[2].people[0].name, "Ann",
        "who is in voice shows without joining"
    );
    assert!(rooms[2].people[0].muted && rooms[3].people.is_empty());
    assert!(rooms[2].people[0].streaming, "who is live shows");
    assert_eq!(rooms[2].people[0].avatar.as_deref(), Some("ann.png"));
    assert!(rooms.iter().all(|room| room.category.is_empty()));
    assert!(!rooms[0].voice && !rooms[0].encrypted && !rooms[0].read_only);
    assert!(rooms[1].read_only && !rooms[1].locked);
    assert_eq!(rooms[2].id, "discord:10:11");
    assert!(rooms[2].voice && !rooms[2].locked);
    assert!(rooms[3].join_locked && !rooms[3].locked);
    assert_eq!(rooms.len(), 4, "hidden channels stay hidden");
    assert_eq!(servers[0].id, "discord:10");
    assert_eq!(servers[0].icon.as_deref(), Some("icon.png"));
    assert_eq!(
        servers[0].channels,
        [
            "discord:10:21",
            "discord:10:22",
            "discord:10:11",
            "discord:10:12"
        ]
    );
    let (rooms, _) = index(&snapshot, true);
    assert!(rooms.len() == 6 && rooms[2].locked && rooms[5].locked);
    // A hidden voice channel lists who is in it, as a voice channel
    // does, though it can't be joined.
    assert_eq!(rooms[5].id, "discord:10:13");
    assert!(rooms[5].voice && rooms[5].join_locked);
    assert_eq!(rooms[5].people.len(), 1);
    assert_eq!(rooms[5].people[0].name, "Bea");
    assert!(rooms[5].people[0].deafened && rooms[5].members == 1);
    assert_eq!(parse_room("discord:10:11"), Some(("10", "11")));
    assert_eq!(parse_room("!room:example.org"), None);
}

#[test]
fn only_one_who_may_manage_a_server_hears_its_invites_are_paused() {
    use icebreak_discord_proto::ready::permission::MANAGE_GUILD;
    let now = icebreak_text::clock::now_ms() / 1000;
    // This account, 1, with @everyone's permissions `everyone`.
    let paused = |everyone: u64, disabled: bool, until: Option<u64>| {
        let snapshot = Snapshot {
            user_id: Some("1".into()),
            servers: vec![MarkedServer::from(Server {
                id: "10".into(),
                owner_id: Some("99".into()),
                roles: std::sync::Arc::new([("10".to_owned(), everyone)].into_iter().collect()),
                invites_disabled: disabled,
                invites_paused_until: until,
                ..Default::default()
            })],
            ..Default::default()
        };
        index(&snapshot, false).1[0].invites_paused_until
    };
    let later = now + 600;
    assert_eq!(paused(MANAGE_GUILD, false, Some(later)), Some(later));
    assert_eq!(paused(MANAGE_GUILD, true, None), Some(u64::MAX), "no end");
    assert_eq!(paused(0, false, Some(later)), None, "without Manage Server");
    assert_eq!(paused(0, true, None), None, "without Manage Server");
    assert_eq!(
        paused(MANAGE_GUILD, false, Some(now - 600)),
        None,
        "resumed"
    );
}
