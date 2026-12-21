//! Jumping in the timeline, and sending offline, live.
use super::*;

#[test]
#[ignore = "requires scripts/test-stack up; creates disposable accounts"]
fn jumping_shows_the_messages_around_one_until_newer_pages_reach_the_present() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    crate::test_support::logging();
    let runtime = icebreak_protocol::runtime::BackgroundRuntime::new().unwrap();
    runtime.block_on(async {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("alice");
        let alice = Session::login(
            data.clone(),
            HOMESERVER,
            &register().await,
            "talk-test-only",
        )
        .await
        .unwrap();
        alice.synchronize().await.unwrap();
        let encrypted = encrypted_room(&alice, "Deep history").await;
        let room = alice.client.get_room(&encrypted).unwrap();
        let mut sent = Vec::new();
        for n in 1..=80 {
            let response = room
                .send(RoomMessageEventContent::text_plain(format!("message {n}")))
                .await
                .unwrap();
            sent.push(response.response.event_id);
        }
        drop(room);
        drop(alice);
        let (commands, mut events, actor) = start(&data).await;
        receive(&mut events, |event| match event {
            Event::Account(Network::Matrix, AccountEvent::Sync(true)) => Some(()),
            _ => None,
        })
        .await;
        commands
            .send(Command::Room(RoomCommand::Open(encrypted.to_string())))
            .unwrap();
        timeline_where(&mut events, |messages| {
            messages.iter().any(|m| m.body == "message 80")
        })
        .await;
        let has = |messages: &[Arc<ChatMessage>], body: &str| {
            messages.iter().any(|message| message.body == body)
        };

        // The messages around an early one show in place of the newest,
        // said before they come.
        let around = |n: usize| {
            Command::Room(RoomCommand::Around {
                room: encrypted.to_string(),
                item: format!("e:{}", sent[n - 1]),
            })
        };
        commands.send(around(5)).unwrap();
        let history = receive(&mut events, |event| match event {
            Event::Room(RoomEvent::HistoryLoaded {
                direction: Direction::Around,
                history,
                ..
            }) => Some(history),
            Event::Room(RoomEvent::Timeline { messages, .. }) if has(&messages, "message 5") => {
                panic!("the window came before it was said")
            }
            _ => None,
        })
        .await;
        assert_eq!(
            history,
            History::Loaded {
                start: false,
                present: false
            }
        );
        let window = timeline_where(&mut events, |messages| has(messages, "message 5")).await;
        assert!(!has(&window, "message 80"), "the newest aren't in it");

        // Newer pages load until they reach the newest, which then
        // follow live messages again.
        let mut pages = 0;
        loop {
            commands
                .send(Command::Room(RoomCommand::Later(encrypted.to_string())))
                .unwrap();
            let history = receive(&mut events, |event| match event {
                Event::Room(RoomEvent::HistoryLoaded {
                    direction: Direction::Later,
                    history,
                    ..
                }) => Some(history),
                _ => None,
            })
            .await;
            pages += 1;
            match history {
                History::Loaded { present: true, .. } => break,
                History::Loaded { .. } if pages < 6 => {}
                history => panic!("{history:?} after {pages} pages"),
            }
        }
        commands
            .send(Command::Room(RoomCommand::Send {
                room: encrypted.to_string(),
                body: "after the window".into(),
                reply: None,
                options: Default::default(),
                files: vec![],
            }))
            .unwrap();
        // The live timeline that took the window's place still has its
        // first messages, so the rows on screen stayed.
        let live = timeline_where(&mut events, |messages| {
            has(messages, "after the window") && has(messages, "message 80")
        })
        .await;
        assert!(has(&window, "message 3"));
        assert!(has(&live, "message 3"), "the window's first messages stay");

        // Back to the present from a window, the newest show again.
        commands.send(around(10)).unwrap();
        timeline_where(&mut events, |messages| {
            has(messages, "message 10") && !has(messages, "message 80")
        })
        .await;
        commands
            .send(Command::Room(RoomCommand::Present(encrypted.to_string())))
            .unwrap();
        timeline_where(&mut events, |messages| has(messages, "after the window")).await;

        // One that isn't in the room says so, and what showed stays.
        commands
            .send(Command::Room(RoomCommand::Around {
                room: encrypted.to_string(),
                item: "e:$missing:localhost".into(),
            }))
            .unwrap();
        receive(&mut events, |event| match event {
            Event::Room(RoomEvent::RoomError { message, .. }) => {
                assert!(message.contains("couldn't find"), "{message}");
                Some(())
            }
            _ => None,
        })
        .await;
        drop(commands);
        tokio::time::timeout(Duration::from_secs(10), actor)
            .await
            .unwrap()
            .unwrap();
    });
}

#[test]
#[ignore = "requires scripts/test-stack up; creates disposable accounts"]
fn offline_messages_wait_survive_restart_and_send_once() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    crate::test_support::logging();
    let runtime = icebreak_protocol::runtime::BackgroundRuntime::new().unwrap();
    runtime.block_on(async {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("alice");
        let mut relay = Relay::new().await;
        let account = register().await;
        let session = Session::login(data.clone(), &relay.url(), &account, "talk-test-only")
            .await
            .unwrap();
        session.synchronize().await.unwrap();
        let encrypted = encrypted_room(&session, "Offline queue").await;
        session.synchronize().await.unwrap();
        drop(session);
        let room = encrypted.to_string();
        let (commands, mut events, actor) = start(&data).await;
        receive(&mut events, |event| match event {
            Event::Account(Network::Matrix, AccountEvent::Sync(true)) => Some(()),
            _ => None,
        })
        .await;
        commands
            .send(Command::Room(RoomCommand::Open(room.clone())))
            .unwrap();
        timeline_where(&mut events, |_| true).await;

        relay.down();
        receive(&mut events, |event| match event {
            Event::Account(Network::Matrix, AccountEvent::Sync(false)) => Some(()),
            _ => None,
        })
        .await;
        commands
            .send(Command::Room(RoomCommand::Send {
                room: room.clone(),
                body: "written offline".into(),
                reply: None,
                options: Default::default(),
                files: vec![],
            }))
            .unwrap();
        receive(&mut events, |event| match event {
            Event::Room(RoomEvent::SendResult { result, .. }) => {
                assert!(result.is_ok());
                Some(())
            }
            _ => None,
        })
        .await;
        let messages = timeline_where(&mut events, |messages| {
            messages
                .iter()
                .any(|m| m.body == "written offline" && m.delivery == Delivery::Waiting)
        })
        .await;
        assert!(
            messages
                .iter()
                .find(|m| m.body == "written offline")
                .unwrap()
                .item
                .starts_with("t:")
        );
        commands
            .send(Command::Room(RoomCommand::Send {
                room: room.clone(),
                body: "cancel me".into(),
                reply: None,
                options: Default::default(),
                files: vec![],
            }))
            .unwrap();
        let messages = timeline_where(&mut events, |messages| {
            messages.iter().any(|m| m.body == "cancel me")
        })
        .await;
        let cancelled = messages
            .iter()
            .find(|m| m.body == "cancel me")
            .unwrap()
            .item
            .clone();
        commands
            .send(Command::Room(RoomCommand::Cancel {
                room: room.clone(),
                item: cancelled,
            }))
            .unwrap();
        timeline_where(&mut events, |messages| {
            !messages.iter().any(|m| m.body == "cancel me")
        })
        .await;

        // Close Icebreak while offline; the next run sends from the encrypted store.
        commands
            .send(Command::Room(RoomCommand::CloseRoom))
            .unwrap();
        drop(commands);
        tokio::time::timeout(Duration::from_secs(10), actor)
            .await
            .unwrap()
            .unwrap();
        let (commands, mut events, actor) = start(&data).await;
        commands
            .send(Command::Room(RoomCommand::Open(room.clone())))
            .unwrap();
        timeline_where(&mut events, |messages| {
            messages
                .iter()
                .any(|m| m.body == "written offline" && m.delivery != Delivery::Sent)
        })
        .await;
        relay.up().await;
        let restored = std::time::Instant::now();
        timeline_where(&mut events, |messages| {
            messages.iter().any(|m| {
                m.body == "written offline"
                    && m.delivery == Delivery::Sent
                    && m.item.starts_with("e:")
            })
        })
        .await;
        println!(
            "queued message sent {:.1}s after the network returned",
            restored.elapsed().as_secs_f64()
        );
        drop(commands);
        tokio::time::timeout(Duration::from_secs(10), actor)
            .await
            .unwrap()
            .unwrap();

        // Only one copy reached the server, and the cancelled message never did.
        let session = Session::restore(data.clone()).await.unwrap();
        session.synchronize().await.unwrap();
        let open = opened(&session, &encrypted).await;
        let _ = open.timeline.paginate_backwards(50).await;
        let bodies: Vec<_> = open
            .timeline
            .items()
            .await
            .iter()
            .filter_map(|item| item.as_event())
            .filter(|event| event.is_remote_event())
            .filter_map(|event| {
                event
                    .content()
                    .as_message()
                    .map(|message| message.body().to_owned())
            })
            .collect();
        assert_eq!(
            bodies
                .iter()
                .filter(|body| *body == "written offline")
                .count(),
            1,
            "{bodies:?}"
        );
        assert!(!bodies.iter().any(|body| body == "cancel me"), "{bodies:?}");
    });
}
