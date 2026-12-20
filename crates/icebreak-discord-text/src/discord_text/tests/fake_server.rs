use super::*;

/// The fake Discord's server and its #general.
pub(super) const FAKE_GUILD: &str = "1400000000000000100";
pub(super) const FAKE_GENERAL: &str = "1400000000000000102";

/// Discord connected to the fake server, once it's online. Run the tests
/// that use it with scripts/test-fake-discord.
pub(super) async fn fake_discord() -> Discord {
    assert!(
        icebreak_discord_proto::client::test_server().is_some(),
        "set ICEBREAK_DISCORD_TEST_SERVER to the fake Discord"
    );
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let discord = Discord::start(icebreak_discord_api::token::load().unwrap()).unwrap();
    let mut snapshots = discord.snapshots();
    tokio::time::timeout(
        Duration::from_secs(10),
        snapshots.wait_for(|snapshot| snapshot.status == Status::Online),
    )
    .await
    .expect("the fake Discord answers")
    .unwrap();
    discord
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs testing/fake_discord.ts and ICEBREAK_DISCORD_TEST_SERVER"]
async fn one_webhook_can_post_as_different_people() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let discord = fake_discord().await;
    let server = icebreak_discord_proto::client::test_server().unwrap();
    let address = server.trim_start_matches("http://").trim_end_matches('/');
    let mut control = tokio::net::TcpStream::connect(address).await.unwrap();
    let request = format!(
        "POST /_control/webhook HTTP/1.1\r\nHost: {address}\r\n\
         Content-Length: 0\r\nConnection: close\r\n\r\n"
    );
    control.write_all(request.as_bytes()).await.unwrap();
    let mut answer = String::new();
    control.read_to_string(&mut answer).await.unwrap();
    assert!(answer.contains("200 OK"), "{answer}");

    let page = discord
        .history(
            FAKE_GUILD,
            FAKE_GENERAL,
            icebreak_discord_api::api::Span::Latest,
        )
        .await
        .unwrap();
    let mut open = OpenChannel::new(&discord::room_id(FAKE_GUILD, FAKE_GENERAL)).unwrap();
    open.loaded(Load::Latest, page);
    let (done, _) = tokio::sync::mpsc::unbounded_channel();
    let rows = open.publish(&discord, &done);
    let [.., robin, sam, again, reply] = rows.as_slice() else {
        panic!("missing webhook posts");
    };
    assert_eq!(robin.sender, sam.sender);
    assert_eq!(robin.author, "Robin");
    assert_eq!(sam.author, "Sam");
    assert!(robin.avatar.as_deref().unwrap().contains("/robin.png"));
    assert!(sam.avatar.as_deref().unwrap().contains("/sam.png"));
    assert_eq!(again.avatar, sam.avatar);
    let quote = reply.reply.as_ref().unwrap();
    assert_eq!(quote.author, robin.author);
    assert_eq!(quote.avatar, robin.avatar);
}

/// Applies finished work until `found` picks an event it led to.
pub(super) async fn until<T>(
    discord: &Discord,
    channels: &mut Channels,
    done: &UnboundedSender<Done>,
    finished: &mut UnboundedReceiver<Done>,
    events: &mut UnboundedReceiver<Event>,
    found: impl Fn(&Event) -> Option<T>,
) -> T {
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            while let Ok(event) = events.try_recv() {
                if let Some(found) = found(&event) {
                    return found;
                }
                if let Event::Room(RoomEvent::RoomError { message, .. }) = event {
                    panic!("{message}");
                }
            }
            let work = finished.recv().await.expect("work goes on");
            let (to, mut from) = tokio::sync::mpsc::unbounded_channel();
            super::finished(work, Some(discord), channels, done, &to);
            drop(to);
            while let Some(event) = from.recv().await {
                if let Some(found) = found(&event) {
                    return found;
                }
                if let Event::Room(RoomEvent::RoomError { message, .. }) = event {
                    panic!("{message}");
                }
            }
        }
    })
    .await
    .expect("timed out waiting for Discord")
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs testing/fake_discord.ts and ICEBREAK_DISCORD_TEST_SERVER"]
async fn earlier_history_loads_a_page_at_a_time_until_the_first_message() {
    let discord = fake_discord().await;
    let (done, mut finished) = tokio::sync::mpsc::unbounded_channel();
    let (events, mut received) = tokio::sync::mpsc::unbounded_channel();
    let mut channels = Channels::default();
    let room = discord::room_id(FAKE_GUILD, FAKE_GENERAL);
    command(
        Command::Room(RoomCommand::Open(room.clone())),
        Ok(&discord),
        &mut channels,
        &done,
        &events,
    );
    let first = until(
        &discord,
        &mut channels,
        &done,
        &mut finished,
        &mut received,
        |event| match event {
            Event::Room(RoomEvent::Timeline { messages, .. }) => Some(messages.len()),
            _ => None,
        },
    )
    .await;
    // The fake's boost is on it, unless the service tests have posted since.
    let page = icebreak_discord_api::api::PAGE;
    assert!(
        (page - 1..=page).contains(&first),
        "the latest page, less a boost on it"
    );
    let mut pages = 0;
    let history = loop {
        // Asking twice while a page loads loads it once.
        for _ in 0..2 {
            command(
                Command::Room(RoomCommand::Earlier(room.clone())),
                Ok(&discord),
                &mut channels,
                &done,
                &events,
            );
        }
        let history = until(
            &discord,
            &mut channels,
            &done,
            &mut finished,
            &mut received,
            |event| match event {
                Event::Room(RoomEvent::HistoryLoaded {
                    direction: Direction::Earlier,
                    history,
                    ..
                }) => Some(*history),
                _ => None,
            },
        )
        .await;
        pages += 1;
        tokio::time::sleep(Duration::from_millis(200)).await;
        while let Ok(work) = finished.try_recv() {
            assert!(
                !matches!(
                    work,
                    Done::History {
                        load: Load::Earlier,
                        ..
                    }
                ),
                "no second page was asked for"
            );
            super::finished(work, Some(&discord), &mut channels, &done, &events);
        }
        let more = History::Loaded {
            start: false,
            present: true,
        };
        if history != more || pages > 20 {
            break history;
        }
    };
    let start = History::Loaded {
        start: true,
        present: true,
    };
    assert_eq!(history, start);
    let open = channels.open.as_ref().unwrap();
    assert!(open.shown.complete);
    assert!(
        open.shown
            .messages
            .values()
            .next()
            .unwrap()
            .content
            .starts_with("Welcome to **Icebreak**"),
        "the channel's first message is loaded"
    );
    // Once it is, asking again says so at once.
    while received.try_recv().is_ok() {}
    command(
        Command::Room(RoomCommand::Earlier(room.clone())),
        Ok(&discord),
        &mut channels,
        &done,
        &events,
    );
    assert!(matches!(
        received.try_recv(),
        Ok(Event::Room(RoomEvent::HistoryLoaded { history, .. })) if history == start
    ));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs testing/fake_discord.ts and ICEBREAK_DISCORD_TEST_SERVER"]
async fn a_channel_reopened_in_step_with_live_events_asks_for_nothing() {
    let discord = fake_discord().await;
    let (done, mut finished) = tokio::sync::mpsc::unbounded_channel();
    let (events, mut received) = tokio::sync::mpsc::unbounded_channel();
    let mut channels = Channels::default();
    let room = discord::room_id(FAKE_GUILD, FAKE_GENERAL);
    let run = |command: Command, channels: &mut Channels| {
        super::command(command, Ok(&discord), channels, &done, &events);
    };
    run(
        Command::Room(RoomCommand::Open(room.clone())),
        &mut channels,
    );
    until(
        &discord,
        &mut channels,
        &done,
        &mut finished,
        &mut received,
        |event| match event {
            Event::Room(RoomEvent::HistoryLoaded {
                direction: Direction::Latest,
                ..
            }) => Some(()),
            _ => None,
        },
    )
    .await;
    // Closed and opened again, it shows what it kept and says its newest
    // messages are in, without asking Discord.
    let reopen = |channels: &mut Channels, received: &mut UnboundedReceiver<Event>| {
        run(Command::Room(RoomCommand::CloseRoom), channels);
        while received.try_recv().is_ok() {}
        run(Command::Room(RoomCommand::Open(room.clone())), channels);
        std::iter::from_fn(|| received.try_recv().ok()).any(|event| {
            matches!(
                event,
                Event::Room(RoomEvent::HistoryLoaded {
                    direction: Direction::Latest,
                    history: History::Loaded { present: true, .. },
                    ..
                })
            )
        })
    };
    assert!(reopen(&mut channels, &mut received), "said at once");
    tokio::time::sleep(Duration::from_millis(300)).await;
    while let Ok(work) = finished.try_recv() {
        assert!(
            !matches!(
                work,
                Done::History {
                    load: Load::Latest,
                    ..
                }
            ),
            "the latest page wasn't asked for again"
        );
    }
    // Once live events may have gone by without it, it asks again.
    run(Command::Room(RoomCommand::CloseRoom), &mut channels);
    channels.missed();
    assert!(!reopen(&mut channels, &mut received), "not until it came");
    let work = tokio::time::timeout(Duration::from_secs(5), finished.recv())
        .await
        .expect("the latest page loads")
        .unwrap();
    assert!(matches!(
        work,
        Done::History {
            load: Load::Latest,
            ..
        }
    ));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs testing/fake_discord.ts and ICEBREAK_DISCORD_TEST_SERVER"]
async fn a_thread_beside_the_open_channel_loads_its_page_and_owns_its_video() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let mut chat = Chat::start().unwrap().expect("the fake's account");
    let mut snapshots = chat.discord.snapshots();
    tokio::time::timeout(
        Duration::from_secs(10),
        snapshots.wait_for(|snapshot| snapshot.status == Status::Online),
    )
    .await
    .expect("the fake Discord answers")
    .unwrap();
    let (events, mut received) = tokio::sync::mpsc::unbounded_channel();
    let general = discord::room_id(FAKE_GUILD, FAKE_GENERAL);
    let (plans, plans_id) = chat
        .discord
        .snapshots()
        .borrow()
        .servers
        .iter()
        .flat_map(|server| server.threads.iter())
        .find(|thread| thread.name == "Plans")
        .map(|thread| (discord::room_id(FAKE_GUILD, &thread.id), thread.id.clone()))
        .expect("the fake's Plans thread");
    // The clip is there before the thread opens, so its first page has it.
    let server = icebreak_discord_proto::client::test_server().unwrap();
    let address = server.trim_start_matches("http://").trim_end_matches('/');
    let mut control = tokio::net::TcpStream::connect(address).await.unwrap();
    control
        .write_all(
            format!(
                "POST /_control/clip?channel={plans_id} HTTP/1.1\r\nHost: {address}\r\n\
                 Content-Length: 0\r\nConnection: close\r\n\r\n"
            )
            .as_bytes(),
        )
        .await
        .unwrap();
    let mut answer = String::new();
    control.read_to_string(&mut answer).await.unwrap();
    assert!(answer.contains("video posted"), "{answer}");

    chat.command(Command::Room(RoomCommand::Open(general.clone())), &events);
    chat.command(
        Command::Room(RoomCommand::Aside(Some(plans.clone()))),
        &events,
    );
    let (item, index, has_carol) = until(
        &chat.discord,
        &mut chat.channels,
        &chat.done,
        &mut chat.finished,
        &mut received,
        |event| match event {
            Event::Room(RoomEvent::Timeline { room, messages }) if *room == plans => {
                messages.iter().find_map(|message| {
                    let index = message
                        .attachments
                        .iter()
                        .position(|attachment| attachment.video)?;
                    let has_carol = messages.iter().any(|message| message.author == "Carol");
                    Some((message.item.clone(), index, has_carol))
                })
            }
            _ => None,
        },
    )
    .await;
    assert!(has_carol, "the thread page includes Carol's message");
    assert_eq!(chat.channels.open.as_ref().unwrap().room, general);
    // Check that the thread owns a playback session. The video player tests
    // exercise decoding separately.
    chat.command(
        Command::Media(MediaCommand::PlayVideo {
            room: plans.clone(),
            item: item.clone(),
            index,
            width: 320,
            height: 180,
            speakers: None,
        }),
        &events,
    );
    let playing = std::iter::from_fn(|| received.try_recv().ok())
        .find_map(|event| match event {
            Event::Media(MediaEvent::Video(video)) => video,
            _ => None,
        })
        .expect("the video state was published");
    assert_eq!(
        (playing.room.as_str(), playing.item.as_str()),
        (plans.as_str(), item.as_str())
    );
    assert!(playing.error.is_none(), "{:?}", playing.error);
    assert!(
        chat.video.is_some(),
        "the thread owns an active playback session"
    );

    // Closing the thread stops its video.
    chat.command(Command::Room(RoomCommand::Aside(None)), &events);
    assert!(chat.channels.aside.is_none());
    assert_eq!(chat.channels.open.as_ref().unwrap().room, general);
    assert!(chat.video.is_none());
    assert!(
        std::iter::from_fn(|| received.try_recv().ok())
            .any(|event| matches!(event, Event::Media(MediaEvent::Video(None))))
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs testing/fake_discord.ts and ICEBREAK_DISCORD_TEST_SERVER"]
async fn a_jump_shows_the_messages_around_one_then_newer_pages_to_the_present() {
    let discord = fake_discord().await;
    let (done, mut finished) = tokio::sync::mpsc::unbounded_channel();
    let (events, mut received) = tokio::sync::mpsc::unbounded_channel();
    let mut channels = Channels::default();
    let room = discord::room_id(FAKE_GUILD, FAKE_GENERAL);
    // Opened by hand, without its latest page, so the window of the fake's
    // short history doesn't reach the newest messages kept at once.
    channels.open = OpenChannel::new(&room);
    let welcome = discord
        .pins(FAKE_GUILD, FAKE_GENERAL)
        .await
        .unwrap()
        .into_iter()
        .find(|message| message.content.starts_with("Welcome to **Icebreak**"))
        .expect("the fake pins Bob's welcome")
        .id;
    let run = |command: Command, channels: &mut Channels| {
        super::command(command, Ok(&discord), channels, &done, &events);
    };
    run(
        Command::Room(RoomCommand::Around {
            room: room.clone(),
            item: format!("d:{welcome}"),
        }),
        &mut channels,
    );
    // Said before the window is published, which then shows the message.
    let said = std::cell::Cell::new(false);
    let window = until(
        &discord,
        &mut channels,
        &done,
        &mut finished,
        &mut received,
        |event| match event {
            Event::Room(RoomEvent::HistoryLoaded {
                direction: Direction::Around,
                history,
                ..
            }) => {
                // The window starts at the first message, which Discord
                // tells by sending less than half a page from before it.
                assert_eq!(
                    *history,
                    History::Loaded {
                        start: true,
                        present: false
                    }
                );
                said.set(true);
                None
            }
            Event::Room(RoomEvent::Timeline { messages, .. }) => {
                assert!(said.get(), "the window comes after it's said");
                Some(messages.clone())
            }
            _ => None,
        },
    )
    .await;
    assert_eq!(window[0].item, format!("d:{welcome}"), "the first message");
    assert!(
        window.len() <= icebreak_discord_api::api::PAGE / 2 + 1,
        "half a page of newer messages, and nothing before the first"
    );
    assert!(channels.open.as_ref().unwrap().detached());
    // Newer pages load as the window scrolls down, until the newest.
    let mut pages = 0;
    let history = loop {
        run(
            Command::Room(RoomCommand::Later(room.clone())),
            &mut channels,
        );
        let history = until(
            &discord,
            &mut channels,
            &done,
            &mut finished,
            &mut received,
            |event| match event {
                Event::Room(RoomEvent::HistoryLoaded {
                    direction: Direction::Later,
                    history,
                    ..
                }) => Some(*history),
                _ => None,
            },
        )
        .await;
        pages += 1;
        if history
            != (History::Loaded {
                start: true,
                present: false,
            })
            || pages > 5
        {
            break history;
        }
    };
    assert!(
        matches!(history, History::Loaded { present: true, .. }),
        "{history:?}"
    );
    let open = channels.open.as_ref().unwrap();
    assert!(!open.detached());
    let ids: Vec<u64> = open.shown.messages.keys().copied().collect();
    assert!(ids.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(ids.len() > window.len(), "the newer pages joined it");
    // Asked again, it says at once that it's at the present.
    run(
        Command::Room(RoomCommand::Later(room.clone())),
        &mut channels,
    );
    assert!(
        std::iter::from_fn(|| received.try_recv().ok()).any(|event| matches!(
            event,
            Event::Room(RoomEvent::HistoryLoaded {
                direction: Direction::Later,
                history: History::Loaded { present: true, .. },
                ..
            })
        ))
    );
}
