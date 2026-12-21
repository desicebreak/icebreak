//! Markdown, replies, reactions, edits, attachments and drafts, live.
use super::*;

#[test]
#[ignore = "requires scripts/test-stack up; creates disposable accounts"]
fn markdown_replies_reactions_edits_attachments_and_drafts() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    crate::test_support::logging();
    let runtime = icebreak_protocol::runtime::BackgroundRuntime::new().unwrap();
    runtime.block_on(async {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("alice");
        let account = register().await;
        let session = Session::login(data.clone(), HOMESERVER, &account, "talk-test-only")
            .await
            .unwrap();
        session.synchronize().await.unwrap();
        let encrypted = encrypted_room(&session, "Conversation features").await;
        let other = encrypted_room(&session, "Forward target").await;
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

        commands
            .send(Command::Room(RoomCommand::Send {
                room: room.clone(),
                body: "**bold** and `code`".into(),
                reply: None,
                options: Default::default(),
                files: vec![],
            }))
            .unwrap();
        let messages = timeline_where(&mut events, |messages| {
            messages
                .iter()
                .any(|m| m.formatted && m.delivery == Delivery::Sent && m.item.starts_with("e:"))
        })
        .await;
        let original = messages.iter().find(|m| m.formatted).unwrap().clone();
        assert_eq!(original.body, "**bold** and `code`");
        assert!(
            original.can_reply && original.can_edit && original.can_delete && original.can_react
        );

        commands
            .send(Command::Room(RoomCommand::Send {
                room: room.clone(),
                body: "plain reply".into(),
                reply: Some(original.item.clone()),
                options: Default::default(),
                files: vec![],
            }))
            .unwrap();
        let messages = timeline_where(&mut events, |messages| {
            messages.iter().any(|m| {
                m.body == "plain reply"
                    && m.reply
                        .as_ref()
                        .is_some_and(|reply| reply.body.contains("bold"))
            })
        })
        .await;
        assert!(
            !messages
                .iter()
                .find(|m| m.body == "plain reply")
                .unwrap()
                .formatted
        );

        commands
            .send(Command::Room(RoomCommand::React {
                room: room.clone(),
                item: original.item.clone(),
                key: "👍".into(),
            }))
            .unwrap();
        timeline_where(&mut events, |messages| {
            messages.iter().any(|m| {
                m.item == original.item
                    && m.reactions
                        == vec![Reaction {
                            key: "👍".into(),
                            count: 1,
                            mine: true,
                        }]
            })
        })
        .await;
        commands
            .send(Command::Room(RoomCommand::React {
                room: room.clone(),
                item: original.item.clone(),
                key: "👍".into(),
            }))
            .unwrap();
        timeline_where(&mut events, |messages| {
            messages
                .iter()
                .any(|m| m.item == original.item && m.reactions.is_empty())
        })
        .await;

        commands
            .send(Command::Room(RoomCommand::Edit {
                room: room.clone(),
                item: original.item.clone(),
                body: "edited *text*".into(),
            }))
            .unwrap();
        receive(&mut events, |event| match event {
            Event::Room(RoomEvent::EditResult { result, .. }) => {
                assert!(result.is_ok());
                Some(())
            }
            _ => None,
        })
        .await;
        timeline_where(&mut events, |messages| {
            messages
                .iter()
                .any(|m| m.item == original.item && m.edited && m.body == "edited *text*")
        })
        .await;

        commands
            .send(Command::Room(RoomCommand::Delete {
                room: room.clone(),
                item: original.item.clone(),
            }))
            .unwrap();
        timeline_where(&mut events, |messages| {
            messages
                .iter()
                .any(|m| m.item == original.item && m.deleted && !m.can_delete)
        })
        .await;

        // An encrypted image round trip: queued upload, decrypted preview, saved file.
        let picture = root.path().join("square.png");
        image::RgbaImage::from_pixel(640, 480, image::Rgba([200, 40, 40, 255]))
            .save(&picture)
            .unwrap();
        commands
            .send(Command::Room(RoomCommand::Send {
                room: room.clone(),
                body: String::new(),
                reply: None,
                options: Default::default(),
                files: vec![picture.clone().into()],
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
        let metadata = timeline_where(&mut events, |messages| {
            messages.iter().any(|m| {
                m.delivery == Delivery::Sent
                    && m.item.starts_with("e:")
                    && m.attachments.first().is_some_and(|a| a.image)
            })
        })
        .await;
        assert!(
            metadata
                .iter()
                .flat_map(|m| &m.attachments)
                .all(|a| a.preview.is_none()),
            "off-screen Matrix images stay as metadata"
        );
        commands
            .send(Command::Room(RoomCommand::VisibleMessages {
                room: room.clone(),
                items: metadata.iter().map(|m| m.item.clone()).collect(),
                at_end: false,
            }))
            .unwrap();
        let messages = timeline_where(&mut events, |messages| {
            messages.iter().any(|m| {
                m.delivery == Delivery::Sent
                    && m.item.starts_with("e:")
                    && m.attachments.first().is_some_and(|a| a.preview.is_some())
            })
        })
        .await;
        let sent = messages.iter().find(|m| !m.attachments.is_empty()).unwrap();
        let reply = messages
            .iter()
            .find(|m| m.body == "plain reply")
            .unwrap()
            .item
            .clone();
        assert!(reply.starts_with("e:"));
        let attachment = sent.attachments.first().unwrap();
        let preview = attachment.preview.as_ref().unwrap();
        assert!(attachment.image && attachment.name == "square.png");
        assert!(preview.width <= PREVIEW_WIDTH && preview.height <= PREVIEW_HEIGHT);
        assert_eq!(&preview.rgba[..4], &[200, 40, 40, 255]);
        let saved = root.path().join("saved.png");
        commands
            .send(Command::Media(MediaCommand::SaveAttachment {
                room: room.clone(),
                item: sent.item.clone(),
                index: 0,
                path: saved.clone(),
            }))
            .unwrap();
        receive(&mut events, |event| match event {
            Event::Media(MediaEvent::Saved { result, .. }) => {
                assert!(result.is_ok());
                Some(())
            }
            _ => None,
        })
        .await;
        assert_eq!(
            std::fs::read(&saved).unwrap(),
            std::fs::read(&picture).unwrap()
        );
        // Forwarding sends the reply's text, without its quote, and the
        // encrypted image again, with a message added to it, into another
        // room, where both decrypt. The deleted message can't be forwarded.
        commands
            .send(Command::Room(RoomCommand::Forward {
                request: 1,
                room: room.clone(),
                item: original.item.clone(),
                target: other.to_string(),
                note: Some("not sent".into()),
                silent: false,
            }))
            .unwrap();
        receive(&mut events, |event| match event {
            Event::Room(RoomEvent::Forwarded { result, .. }) => {
                assert_eq!(
                    result,
                    Err(ForwardFailure::Forward(
                        "This message can't be forwarded.".into()
                    ))
                );
                Some(())
            }
            _ => None,
        })
        .await;
        for item in [&reply, &sent.item] {
            commands
                .send(Command::Room(RoomCommand::Forward {
                    request: 2,
                    room: room.clone(),
                    item: item.clone(),
                    target: other.to_string(),
                    note: (item == &sent.item).then(|| "have a look".into()),
                    silent: false,
                }))
                .unwrap();
            receive(&mut events, |event| match event {
                Event::Room(RoomEvent::Forwarded { room, result, .. })
                    if room == other.as_str() =>
                {
                    assert_eq!(result, Ok(()));
                    Some(())
                }
                _ => None,
            })
            .await;
        }
        commands
            .send(Command::Room(RoomCommand::VisibleMessages {
                room: room.clone(),
                items: vec![],
                at_end: false,
            }))
            .unwrap();
        timeline_where(&mut events, |messages| {
            messages.iter().any(|m| m.item == sent.item)
                && messages
                    .iter()
                    .flat_map(|m| &m.attachments)
                    .all(|a| a.preview.is_none())
        })
        .await;
        commands
            .send(Command::Room(RoomCommand::Open(other.to_string())))
            .unwrap();
        let metadata = timeline_where(&mut events, |messages| {
            messages
                .iter()
                .any(|m| m.body == "plain reply" && m.delivery == Delivery::Sent)
                && messages
                    .iter()
                    .any(|m| m.body == "have a look" && m.delivery == Delivery::Sent)
                && messages.iter().any(|m| {
                    m.delivery == Delivery::Sent
                        && m.item.starts_with("e:")
                        && m.attachments.first().is_some_and(|a| a.image)
                })
        })
        .await;
        commands
            .send(Command::Room(RoomCommand::VisibleMessages {
                room: other.to_string(),
                items: metadata.iter().map(|m| m.item.clone()).collect(),
                at_end: false,
            }))
            .unwrap();
        timeline_where(&mut events, |messages| {
            messages.iter().any(|m| {
                m.body == "plain reply" && m.reply.is_none() && m.delivery == Delivery::Sent
            }) && messages.iter().any(|m| {
                m.delivery == Delivery::Sent
                    && m.attachments.first().is_some_and(|a| {
                        a.preview
                            .as_ref()
                            .is_some_and(|p| p.rgba[..4] == [200, 40, 40, 255])
                    })
            })
        })
        .await;
        commands
            .send(Command::Room(RoomCommand::Open(room.clone())))
            .unwrap();
        timeline_where(&mut events, |messages| {
            messages.iter().any(|m| m.item == sent.item)
        })
        .await;
        let file = root.path().join("notes.txt");
        std::fs::write(&file, "attachment text").unwrap();
        commands
            .send(Command::Room(RoomCommand::Send {
                room: room.clone(),
                body: String::new(),
                reply: None,
                options: Default::default(),
                files: vec![file.into()],
            }))
            .unwrap();
        timeline_where(&mut events, |messages| {
            messages.iter().any(|m| {
                m.delivery == Delivery::Sent
                    && m.attachments
                        .first()
                        .is_some_and(|a| !a.image && a.name == "notes.txt" && a.size == Some(15))
            })
        })
        .await;

        commands
            .send(Command::Room(RoomCommand::SaveDraft {
                room: room.clone(),
                body: "unfinished thought".into(),
            }))
            .unwrap();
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
        let draft = receive(&mut events, |event| match event {
            Event::Room(RoomEvent::Draft { body, .. }) => Some(body),
            Event::Room(RoomEvent::Timeline { .. }) => {
                panic!("the draft must arrive before the timeline")
            }
            _ => None,
        })
        .await;
        assert_eq!(draft, "unfinished thought");
        commands
            .send(Command::Room(RoomCommand::SaveDraft {
                room: room.clone(),
                body: String::new(),
            }))
            .unwrap();
        commands
            .send(Command::Room(RoomCommand::Send {
                room: room.clone(),
                body: "after the draft".into(),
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

        // The SDK stores the image encrypted: the server only sees an encrypted event and file.
        // The actor holds the session lock until it stops.
        drop(commands);
        tokio::time::timeout(Duration::from_secs(10), actor)
            .await
            .unwrap()
            .unwrap();
        let restored = Session::restore(data.clone()).await.unwrap();
        restored.synchronize().await.unwrap();
        let id = OwnedEventId::try_from(sent.item.strip_prefix("e:").unwrap()).unwrap();
        let raw = restored
            .client
            .send(get_room_event::v3::Request::new(
                encrypted.clone(),
                id.clone(),
            ))
            .await
            .unwrap();
        assert_eq!(
            raw.event.get_field::<String>("type").unwrap().as_deref(),
            Some("m.room.encrypted")
        );
        let event = restored
            .client
            .get_room(&encrypted)
            .unwrap()
            .event(&id, None)
            .await
            .unwrap();
        let content = event
            .raw()
            .get_field::<serde_json::Value>("content")
            .unwrap()
            .unwrap();
        assert!(
            content.get("file").is_some() && content.get("url").is_none(),
            "{content}"
        );
        assert!(
            restored
                .client
                .get_room(&encrypted)
                .unwrap()
                .load_composer_draft(None)
                .await
                .unwrap()
                .is_none()
        );
    });
}
