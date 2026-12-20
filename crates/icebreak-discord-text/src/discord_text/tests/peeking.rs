use super::*;
use icebreak_model::chat::{MentionsQuery, SearchSort, Searched};

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs testing/fake_discord.ts and ICEBREAK_DISCORD_TEST_SERVER"]
async fn peeking_shows_the_newest_messages_and_keeps_nothing() {
    let discord = fake_discord().await;
    let (done, mut finished) = tokio::sync::mpsc::unbounded_channel();
    let (events, mut received) = tokio::sync::mpsc::unbounded_channel();
    let mut channels = Channels::default();
    let room = discord::room_id(FAKE_GUILD, FAKE_GENERAL);
    let peek = |room: &str| {
        Command::Room(RoomCommand::Peek {
            room: room.to_owned(),
        })
    };
    let peeked = |event: &Event| match event {
        Event::Room(RoomEvent::Peeked { result, .. }) => Some(result.clone()),
        _ => None,
    };
    // Not kept: Discord is asked, and nothing of it stays.
    command(peek(&room), Ok(&discord), &mut channels, &done, &events);
    let asked = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let event = received.recv().await.expect("events go on");
            if let Some(result) = peeked(&event) {
                return result;
            }
        }
    })
    .await
    .expect("timed out waiting for Discord")
    .unwrap();
    assert!(!asked.is_empty() && asked.len() <= icebreak_model::chat::PEEK_MESSAGES);
    assert!(
        asked
            .windows(2)
            .all(|pair| pair[0].timestamp <= pair[1].timestamp)
    );
    assert!(channels.open.is_none() && channels.recent.is_empty());

    // Opened, then closed: the channel kept follows live events, so its
    // newest messages answer at once, the same.
    command(
        Command::Room(RoomCommand::Open(room.clone())),
        Ok(&discord),
        &mut channels,
        &done,
        &events,
    );
    until(
        &discord,
        &mut channels,
        &done,
        &mut finished,
        &mut received,
        |event| {
            matches!(
                event,
                Event::Room(RoomEvent::HistoryLoaded {
                    direction: Direction::Latest,
                    ..
                })
            )
            .then_some(())
        },
    )
    .await;
    command(
        Command::Room(RoomCommand::CloseRoom),
        Ok(&discord),
        &mut channels,
        &done,
        &events,
    );
    while received.try_recv().is_ok() {}
    command(peek(&room), Ok(&discord), &mut channels, &done, &events);
    let Ok(Event::Room(RoomEvent::Peeked {
        result: Ok(kept), ..
    })) = received.try_recv()
    else {
        panic!("a kept channel answers at once");
    };
    assert!(!kept.is_empty() && kept.len() <= icebreak_model::chat::PEEK_MESSAGES);
    assert!(
        kept.windows(2)
            .all(|pair| pair[0].timestamp <= pair[1].timestamp)
    );
    assert_eq!(channels.recent.len(), 1, "it stays as it was");

    // Only Discord's rooms are peeked at.
    command(
        peek("!room:example.org"),
        Ok(&discord),
        &mut channels,
        &done,
        &events,
    );
    assert!(matches!(
        received.try_recv(),
        Ok(Event::Room(RoomEvent::Peeked { result: Err(_), .. }))
    ));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs testing/fake_discord.ts and ICEBREAK_DISCORD_TEST_SERVER"]
async fn the_inbox_gets_the_messages_after_a_read_mark_oldest_first() {
    let discord = fake_discord().await;
    let (done, _finished) = tokio::sync::mpsc::unbounded_channel();
    let (events, mut received) = tokio::sync::mpsc::unbounded_channel();
    let mut channels = Channels::default();
    let room = discord::room_id(FAKE_GUILD, FAKE_GENERAL);
    let mut ask = async |after: Option<String>| {
        command(
            Command::Room(RoomCommand::Unreads {
                room: room.clone(),
                after,
            }),
            Ok(&discord),
            &mut channels,
            &done,
            &events,
        );
        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                if let Event::Room(RoomEvent::Unreads { result, .. }) =
                    received.recv().await.expect("events go on")
                {
                    return result;
                }
            }
        })
        .await
        .expect("timed out waiting for Discord")
        .unwrap()
    };
    // Without a read mark: the newest, oldest first.
    let newest = ask(None).await;
    assert!(!newest.messages.is_empty());
    assert!(newest.messages.len() <= icebreak_model::chat::INBOX_UNREADS);
    assert!(
        newest
            .messages
            .windows(2)
            .all(|pair| pair[0].timestamp <= pair[1].timestamp)
    );
    // After the oldest of those: the rest, in order, and no more.
    let first = newest.messages[0].item.clone();
    let after = ask(Some(first.clone())).await;
    assert_eq!(after.messages.len(), newest.messages.len() - 1);
    assert_eq!(
        after.messages.first().map(|message| &message.item),
        newest.messages.get(1).map(|message| &message.item)
    );
    assert!(!after.more);
    assert!(
        channels.open.is_none() && channels.recent.is_empty(),
        "nothing kept"
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs testing/fake_discord.ts and ICEBREAK_DISCORD_TEST_SERVER"]
async fn a_server_channels_pins_and_search_show_its_members() {
    let discord = fake_discord().await;
    let (done, _finished) = tokio::sync::mpsc::unbounded_channel();
    let (events, mut received) = tokio::sync::mpsc::unbounded_channel();
    let mut channels = Channels::default();
    let room = discord::room_id(FAKE_GUILD, FAKE_GENERAL);
    // These answer straight from the account, with no channel work; with
    // no command, the next answer comes.
    let mut run = async |command: Option<Command>| {
        if let Some(command) = command {
            self::command(command, Ok(&discord), &mut channels, &done, &events);
        }
        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                let event = received.recv().await.expect("events go on");
                // Discord indexing the server first goes by.
                if matches!(
                    event,
                    Event::Room(RoomEvent::Found {
                        result: Ok(Searched::Indexing { again: true }),
                        ..
                    })
                ) {
                    continue;
                }
                if matches!(
                    event,
                    Event::Room(RoomEvent::Pins { .. }) | Event::Room(RoomEvent::Found { .. })
                ) {
                    return event;
                }
            }
        })
        .await
        .expect("timed out waiting for Discord")
    };
    let Event::Room(RoomEvent::Pins {
        result: Ok(pins), ..
    }) = run(Some(Command::Room(RoomCommand::Pins {
        room: room.clone(),
    })))
    .await
    else {
        panic!("the pins came")
    };
    assert_eq!(pins.len(), 1);
    assert_eq!(pins[0].author, "Bob");
    assert_eq!(pins[0].color, Some(0x3498db), "Bob is a Mod");
    // Then again with their pictures, of which the welcome has none.
    let Event::Room(RoomEvent::Pins {
        result: Ok(again), ..
    }) = run(None).await
    else {
        panic!("the pins came again")
    };
    assert_eq!(again, pins);

    // A search of the whole server, each result with its channel.
    let search = |query: &str| {
        Command::Room(RoomCommand::Search {
            place: discord::server_id(FAKE_GUILD),
            query: query.into(),
            sort: SearchSort::Newest,
            offset: 0,
        })
    };
    let found = |event| match event {
        Event::Room(RoomEvent::Found {
            result: Ok(Searched::Page { total, hits, .. }),
            ..
        }) => Ok((total, hits)),
        Event::Room(RoomEvent::Found { result, .. }) => Err(format!("{result:?}")),
        _ => panic!("expected search results"),
    };
    let (total, hits) = found(run(Some(search("welcome"))).await).unwrap();
    assert_eq!(total, 2);
    assert_eq!(hits[0].room, room);
    let first = &hits[0].message;
    assert_eq!(first.body, "The welcome has the plan");
    assert_eq!(first.author, "Bob");
    assert_eq!(first.color, Some(0x3498db));
    assert!(
        first
            .avatar
            .as_deref()
            .is_some_and(|avatar| avatar.contains("/avatars/1400000000000000002/"))
    );

    // Filters name people and channels, which Icebreak finds by id.
    let (total, hits) =
        found(run(Some(search("welcome from:bob in:#general has:link"))).await).unwrap();
    assert_eq!(total, 1, "Bob's welcome carries a link");
    assert!(hits[0].message.body.starts_with("Welcome to **Icebreak**"));
    // Someone or somewhere unknown is words, as in Discord's box.
    let (total, _) = found(run(Some(search("from:nobody"))).await).unwrap();
    assert_eq!(total, 0);
    let (total, _) = found(run(Some(search("welcome in:nowhere"))).await).unwrap();
    assert_eq!(total, 0, "no welcome says nowhere");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs testing/fake_discord.ts and ICEBREAK_DISCORD_TEST_SERVER"]
async fn recent_mentions_come_newest_first_with_their_rooms() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let discord = fake_discord().await;
    let (done, _finished) = tokio::sync::mpsc::unbounded_channel();
    let (events, mut received) = tokio::sync::mpsc::unbounded_channel();
    let mut channels = Channels::default();
    // Bob mentions her in #general, as Discord's Mentions inbox would list it.
    let server = icebreak_discord_proto::client::test_server().unwrap();
    let address = server.trim_start_matches("http://").trim_end_matches('/');
    let mut control = tokio::net::TcpStream::connect(address).await.unwrap();
    control
        .write_all(
            format!(
                "POST /_control/mention HTTP/1.1\r\nHost: {address}\r\n\
                 Content-Length: 0\r\nConnection: close\r\n\r\n"
            )
            .as_bytes(),
        )
        .await
        .unwrap();
    let mut answer = String::new();
    control.read_to_string(&mut answer).await.unwrap();
    assert!(answer.contains("Bob mentioned Alice"), "{answer}");

    self::command(
        Command::Room(RoomCommand::RecentMentions(Default::default())),
        Ok(&discord),
        &mut channels,
        &done,
        &events,
    );
    let mentions = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if let Event::Room(RoomEvent::RecentMentions {
                result: Ok(mentions),
                ..
            }) = received.recv().await.expect("events go on")
            {
                return mentions;
            }
        }
    })
    .await
    .expect("timed out waiting for Discord");
    assert_eq!(mentions.len(), 1);
    let (room, message) = &mentions[0];
    assert_eq!(*room, discord::room_id(FAKE_GUILD, FAKE_GENERAL));
    assert!(message.body.contains("are you in for co-op tonight?"));
    assert_eq!(message.author, "Bob");
    assert_eq!(message.color, Some(0x3498db), "Bob is a Mod");
    assert_eq!(message.sender, discord::sender_id("1400000000000000002"));
    // Every way Bob calls on her lists, among them a reply to her message:
    // a reply that pings her holds no `<@id>` in its text, so the fetch
    // marks it from its metadata, as the timeline does.
    let mut control = tokio::net::TcpStream::connect(address).await.unwrap();
    control
        .write_all(
            format!(
                "POST /_control/mentions HTTP/1.1\r\nHost: {address}\r\n\
                 Content-Length: 0\r\nConnection: close\r\n\r\n"
            )
            .as_bytes(),
        )
        .await
        .unwrap();
    let mut answer = String::new();
    control.read_to_string(&mut answer).await.unwrap();
    assert!(answer.contains("Bob mentioned Alice"), "{answer}");
    self::command(
        Command::Room(RoomCommand::RecentMentions(Default::default())),
        Ok(&discord),
        &mut channels,
        &done,
        &events,
    );
    let mentions = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if let Event::Room(RoomEvent::RecentMentions {
                result: Ok(mentions),
                ..
            }) = received.recv().await.expect("events go on")
            {
                return mentions;
            }
        }
    })
    .await
    .expect("timed out waiting for Discord");
    assert_eq!(mentions.len(), 1 + 5);
    assert!(
        mentions.iter().any(
            |(_, message)| message.body.contains("Good idea, bring the big one")
                && (message.mentions_me || message.replies_to_me)
        ),
        "a reply that pings her stays marked"
    );
    // Nothing else mentioned her, and what was fetched stays.
    self::command(
        Command::Room(RoomCommand::RecentMentions(Default::default())),
        Ok(&discord),
        &mut channels,
        &done,
        &events,
    );
    let again = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if let Event::Room(RoomEvent::RecentMentions {
                result: Ok(mentions),
                ..
            }) = received.recv().await.expect("events go on")
            {
                return mentions;
            }
        }
    })
    .await
    .expect("timed out waiting for Discord");
    assert_eq!(again, mentions);
    // The filter goes with the request: in this server, without @everyone
    // and @here, the answer saying what it was for.
    let query = MentionsQuery {
        everyone: false,
        roles: true,
        server: Some(discord::server_id(FAKE_GUILD)),
    };
    self::command(
        Command::Room(RoomCommand::RecentMentions(query.clone())),
        Ok(&discord),
        &mut channels,
        &done,
        &events,
    );
    let (answered, filtered) = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if let Event::Room(RoomEvent::RecentMentions {
                query,
                result: Ok(mentions),
            }) = received.recv().await.expect("events go on")
            {
                return (query, mentions);
            }
        }
    })
    .await
    .expect("timed out waiting for Discord");
    assert_eq!(answered, query);
    assert_eq!(filtered.len(), 1 + 3, "the @everyone and @here pings go");
}
