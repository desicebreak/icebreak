//! What the chat actor asks of a Matrix account: its commands.

use super::*;

impl Matrix {
    /// Carries out a command for a Matrix room or the account. Returns false
    /// once signed out, which ends the chat actor.
    pub async fn command(
        &mut self,
        command: Command,
        calls: &mut CallOffer,
        events: &UnboundedSender<Event>,
    ) -> bool {
        let session = &self.session;
        let client = &self.client;
        let open = &mut self.open;
        match command {
            Command::Room(RoomCommand::CloseRoom) => {
                *open = None;
                self.updates = Box::pin(futures_util::stream::pending());
            }
            Command::Room(RoomCommand::Open(id)) => {
                *open = None;
                self.updates = Box::pin(futures_util::stream::pending());
                // Another network's room opening closes this one, and that's all.
                if Network::of(&id) == Network::Discord {
                    return true;
                }
                let room = client.get_room(&match OwnedRoomId::try_from(id.clone()) {
                    Ok(id) => id,
                    Err(_) => return true,
                });
                let Some(room) = room else {
                    let _ = events.send(Event::Room(RoomEvent::RoomError {
                        room: id,
                        message: "This room is no longer joined. Select another conversation."
                            .into(),
                    }));
                    return true;
                };
                if let Ok(Some(draft)) = room.load_composer_draft(None).await
                    && matches!(draft.draft_type, ComposerDraftType::NewMessage)
                    && !draft.plain_text.trim().is_empty()
                {
                    let _ = events.send(Event::Room(RoomEvent::Draft {
                        room: id.clone(),
                        body: draft.plain_text,
                    }));
                }
                match TimelineBuilder::new(&room).build().await {
                    Ok(active) => {
                        let (_, stream) = active.subscribe().await;
                        self.updates = Box::pin(stream.map(|_| ()));
                        let mut active = OpenRoom {
                            timeline: Arc::new(active),
                            focused: false,
                            start: false,
                            pictures: HashMap::new(),
                            requested: HashSet::new(),
                            visible: HashSet::new(),
                            rendered: HashMap::new(),
                            tasks: JoinSet::new(),
                            members: None,
                        };
                        load_members(&mut active, events);
                        watch_typing(&mut active, &room, events);
                        publish_timeline(&mut active, client, &self.media_sender, events, false)
                            .await;
                        // Sync often delivers only the latest event; fill the first screen.
                        if active.timeline.items().await.len() < usize::from(HISTORY_PAGE) {
                            active.start = active
                                .timeline
                                .paginate_backwards(HISTORY_PAGE)
                                .await
                                .unwrap_or(false);
                            publish_timeline(
                                &mut active,
                                client,
                                &self.media_sender,
                                events,
                                false,
                            )
                            .await;
                        }
                        *open = Some(active);
                    }
                    Err(_) => {
                        let _ = events.send(Event::Room(RoomEvent::RoomError {
                            room: id,
                            message: "Could not open this conversation. Select it again to retry."
                                .into(),
                        }));
                    }
                }
            }
            Command::Room(RoomCommand::Typing { room, typing }) => {
                typing_notice(client, &room, typing);
            }
            Command::Room(RoomCommand::MarkRead { room, .. }) => mark_read(client, &room),
            Command::People(PeopleCommand::FindPeople { query }) => {
                find_people(client, query, events);
            }
            Command::People(PeopleCommand::StartDm { id, .. }) => start_dm(client, id, events),
            Command::Room(RoomCommand::Send {
                room,
                body,
                reply,
                options,
                files,
            }) => {
                typing_notice(client, &room, false);
                // A Matrix message carries one file, so each goes on its own,
                // then the text. Matrix has no spoiler for a file.
                let send_text = files.is_empty() || !body.trim().is_empty();
                let mut result = Ok(());
                for file in files {
                    result = attach(session, open.as_ref(), &room, &file.path, file.name).await;
                    if result.is_err() {
                        break;
                    }
                }
                if result.is_ok() && send_text {
                    let reply = reply.as_deref().map(|item| (item, !options.quiet_reply));
                    result = send(session, open.as_ref(), &room, &body, reply).await;
                }
                let _ = events.send(Event::Room(RoomEvent::SendResult { room, body, result }));
            }
            Command::Room(RoomCommand::Answer { room, body }) => {
                let result = answer(session, client, &room, &body)
                    .await
                    .map_err(Into::into);
                let _ = events.send(Event::Room(RoomEvent::Answered { room, body, result }));
            }
            Command::Room(RoomCommand::Edit { room, item, body }) => {
                let result = edit(session, open.as_ref(), &room, &item, &body)
                    .await
                    .map_err(Into::into);
                let _ = events.send(Event::Room(RoomEvent::EditResult { room, item, result }));
            }
            Command::Room(RoomCommand::Forward {
                request,
                room,
                item,
                target,
                note,
                ..
            }) => {
                let result = forward(session, open.as_ref(), &room, &item, &target, note).await;
                let _ = events.send(Event::Room(RoomEvent::Forwarded {
                    request,
                    room: target,
                    result,
                }));
            }
            Command::Room(RoomCommand::React { room, item, key }) => {
                let result = match (active_timeline(open.as_ref(), &room), parse_item(&item)) {
                    (Some(timeline), Some(id)) if !key.is_empty() && key.len() <= 64 => timeline
                        .toggle_reaction(&id, &key)
                        .await
                        .map(|_| ())
                        .map_err(|_| ()),
                    _ => Err(()),
                };
                if result.is_err() {
                    let _ = events.send(Event::Room(RoomEvent::RoomError {
                        room,
                        message:
                            "Could not change the reaction. Check your connection and try again."
                                .into(),
                    }));
                }
            }
            Command::Room(RoomCommand::Reactors {
                room,
                item,
                key,
                after,
                limit,
            }) => {
                let result = match active_timeline(open.as_ref(), &room) {
                    Some(timeline) => {
                        Ok(reactors(timeline, &item, &key, after.as_deref(), limit).await)
                    }
                    None => Err("Open this conversation again, then retry.".into()),
                };
                let _ = events.send(Event::Room(RoomEvent::Reactors {
                    room,
                    item,
                    key,
                    after,
                    limit,
                    result,
                }));
            }
            // Icebreak removes others' Matrix reactions only as Discord's.
            Command::Room(RoomCommand::RemoveReactor { .. }) => {}
            // Icebreak shows only Discord's polls.
            Command::Room(RoomCommand::Vote { .. })
            | Command::Room(RoomCommand::SendPoll { .. })
            | Command::Room(RoomCommand::EndPoll { .. })
            | Command::Room(RoomCommand::Voters { .. }) => {}
            // Icebreak pins and suppresses embeds only on Discord's messages.
            Command::Room(RoomCommand::Pin { .. })
            | Command::Room(RoomCommand::SuppressEmbeds { .. }) => {}
            // Matrix's attachments have no address, which copying asks for.
            Command::Media(MediaCommand::CopyAttachment { .. }) => {}
            Command::Room(RoomCommand::Delete { room, item }) => {
                let result = match (active_timeline(open.as_ref(), &room), parse_item(&item)) {
                    (Some(timeline), Some(id)) => timeline.redact(&id, None).await.map_err(|_| ()),
                    _ => Err(()),
                };
                if result.is_err() {
                    let _ = events.send(Event::Room(RoomEvent::RoomError {
                        room,
                        message:
                            "Could not delete the message. Check your connection and try again."
                                .into(),
                    }));
                }
            }
            Command::Room(RoomCommand::Retry { room, item }) => {
                if let (Some(timeline), Some(id)) =
                    (active_timeline(open.as_ref(), &room), parse_item(&item))
                {
                    // A recoverable failure paused the whole room; resume it too.
                    timeline.room().send_queue().set_enabled(true);
                    let _ = timeline.retry_send(&id, SendTarget::Event).await;
                }
            }
            Command::Room(RoomCommand::Cancel { room, item }) => {
                let result = match (active_timeline(open.as_ref(), &room), parse_item(&item)) {
                    (Some(timeline), Some(id)) => timeline
                        .abort_send(&id, SendTarget::Event)
                        .await
                        .map_err(|_| ()),
                    _ => Err(()),
                };
                if !matches!(result, Ok(true)) {
                    let _ = events.send(Event::Room(RoomEvent::RoomError {
                        room,
                        message: "That message was already sent, so it could not be cancelled."
                            .into(),
                    }));
                }
            }
            // Matrix messages carry one attachment.
            Command::Media(MediaCommand::SaveAttachment {
                room, item, path, ..
            }) => {
                save_attachment(client, open.as_ref(), room, &item, path, events).await;
            }
            Command::Media(MediaCommand::ViewImage {
                request,
                room,
                item,
                index,
            }) => {
                view_image(client, open, request, room, item, index, events).await;
            }
            Command::Room(RoomCommand::SaveDraft { room, body }) => {
                if let Ok(id) = OwnedRoomId::try_from(room)
                    && let Some(room) = client.get_room(&id)
                {
                    let _ = if body.trim().is_empty() {
                        room.clear_composer_draft(None).await
                    } else {
                        room.save_composer_draft(
                            ComposerDraft {
                                plain_text: body,
                                html_text: None,
                                draft_type: ComposerDraftType::NewMessage,
                                attachments: vec![],
                            },
                            None,
                        )
                        .await
                    };
                }
            }
            Command::Room(RoomCommand::Earlier(id)) => {
                // The actor carries out one command at a time, so a room
                // loads one page at once.
                let history = match open.as_mut().filter(|active| active.id() == id) {
                    Some(active) => match active.timeline.paginate_backwards(HISTORY_PAGE).await {
                        Ok(start) => {
                            active.start = start;
                            publish_timeline(active, client, &self.media_sender, events, false)
                                .await;
                            active.history()
                        }
                        Err(_) => {
                            let _ = events.send(Event::Room(RoomEvent::RoomError { room: id.clone(), message: "Could not load older messages. Check your connection and try again.".into() }));
                            History::Failed
                        }
                    },
                    None => History::Failed,
                };
                let _ = events.send(Event::Room(RoomEvent::HistoryLoaded {
                    room: id,
                    direction: Direction::Earlier,
                    history,
                }));
            }
            Command::Room(RoomCommand::Later(id)) => {
                let history = match open.as_mut().filter(|active| active.id() == id) {
                    Some(active) if active.focused => {
                        match active.timeline.paginate_forwards(HISTORY_PAGE).await {
                            Ok(end) => {
                                // A window doesn't follow live messages, so
                                // at the newest one the live timeline takes
                                // its place. It starts from the newest the
                                // SDK keeps, and earlier pages load until it
                                // has the window's first message again: rows
                                // going from above the screen would move it.
                                if end {
                                    let first = active.first_event().await;
                                    let pages = active.timeline.items().await.len()
                                        / usize::from(HISTORY_PAGE)
                                        + 1;
                                    let start = active.start;
                                    if active.refocus(None, &mut self.updates).await {
                                        active.start = start;
                                        for _ in 0..pages {
                                            let reached = match &first {
                                                Some(first) => active.has_event(first).await,
                                                None => true,
                                            };
                                            if reached {
                                                break;
                                            }
                                            match active
                                                .timeline
                                                .paginate_backwards(HISTORY_PAGE)
                                                .await
                                            {
                                                Ok(false) => {}
                                                Ok(true) => {
                                                    active.start = true;
                                                    break;
                                                }
                                                Err(_) => break,
                                            }
                                        }
                                    }
                                }
                                publish_timeline(active, client, &self.media_sender, events, false)
                                    .await;
                                active.history()
                            }
                            Err(_) => {
                                let _ = events.send(Event::Room(RoomEvent::RoomError {
                                    room: id.clone(),
                                    message: "Could not load newer messages. Check your connection and try again.".into(),
                                }));
                                History::Failed
                            }
                        }
                    }
                    Some(active) => active.history(),
                    None => History::Failed,
                };
                let _ = events.send(Event::Room(RoomEvent::HistoryLoaded {
                    room: id,
                    direction: Direction::Later,
                    history,
                }));
            }
            Command::Room(RoomCommand::Around { room, item }) => {
                let Some(active) = open.as_mut().filter(|active| active.id() == room) else {
                    let _ = events.send(Event::Room(RoomEvent::HistoryLoaded {
                        room,
                        direction: Direction::Around,
                        history: History::Failed,
                    }));
                    return true;
                };
                let event = match parse_item(&item) {
                    Some(TimelineEventItemId::EventId(event)) => Some(event),
                    _ => None,
                };
                let found = match event {
                    Some(event) => active.refocus(Some(event), &mut self.updates).await,
                    None => false,
                };
                if !found {
                    let _ = events.send(Event::Room(RoomEvent::RoomError {
                        room: room.clone(),
                        message: "Icebreak couldn't find that message.".into(),
                    }));
                }
                // Said before the window is published; see RoomCommand::Around.
                let _ = events.send(Event::Room(RoomEvent::HistoryLoaded {
                    room,
                    direction: Direction::Around,
                    history: if found {
                        active.history()
                    } else {
                        History::Failed
                    },
                }));
                publish_timeline(active, client, &self.media_sender, events, false).await;
            }
            Command::Room(RoomCommand::Present(room)) => {
                if let Some(active) = open
                    .as_mut()
                    .filter(|active| active.id() == room && active.focused)
                    && active.refocus(None, &mut self.updates).await
                {
                    publish_timeline(active, client, &self.media_sender, events, false).await;
                }
            }
            Command::Room(RoomCommand::VisibleMessages { room, items, .. }) => {
                if let Some(active) = open.as_mut().filter(|active| active.id() == room) {
                    let visible = items.into_iter().collect();
                    if active.visible != visible {
                        active.visible = visible;
                        publish_timeline(active, client, &self.media_sender, events, true).await;
                    }
                }
            }
            Command::Account(AccountCommand::Recover(key)) => {
                if calls.in_call() {
                    let _ = events.send(Event::Error(
                        "Leave voice before recovering this device.".into(),
                    ));
                    return true;
                }
                if let Some(previous) = self.sync.take() {
                    previous.stop().await;
                }
                let result = session.recover(&key).await;
                self.trusted = session.device_is_trusted().await.unwrap_or(false);
                let _ = events.send(Event::Account(Network::Matrix, AccountEvent::Trust {
                    trusted: self.trusted,
                    error: result.err().map(
                        |_| "Recovery failed. Check your recovery key and connection, then retry.",
                    ),
                }));
                self.restart_sync = true;
            }
            Command::Account(AccountCommand::RefreshTrust) => {
                if let Some(user) = client.user_id() {
                    let _ = client.encryption().request_user_identity(user).await;
                }
                let result = session.device_is_trusted().await;
                self.trusted = result.as_ref().copied().unwrap_or(false);
                if !self.trusted {
                    calls.leave();
                }
                let _ = events.send(Event::Account(Network::Matrix, AccountEvent::Trust {
                    trusted: result.as_ref().copied().unwrap_or(false),
                    error: result.err().map(
                        |_| "Could not check device verification. Check your connection and retry.",
                    ),
                }));
            }
            Command::Account(AccountCommand::RetrySync) => self.restart_sync = true,
            Command::Account(AccountCommand::Logout(_)) => {
                calls.withdraw().await;
                if let Some(previous) = self.sync.take() {
                    previous.stop().await;
                }
                match session.logout().await {
                    Ok(()) => {
                        let _ =
                            events.send(Event::Account(Network::Matrix, AccountEvent::LoggedOut));
                        return false;
                    }
                    Err(_) => {
                        calls.offer(Arc::new(MatrixCalls(session.lease())));
                        let _ = events.send(Event::Error("Sign-out failed. Your session is kept. Check the connection and try again.".into()));
                        self.restart_sync = true;
                    }
                }
            }
            // `Command::route` sends the rest elsewhere: voice, and what
            // only Discord answers. Matrix videos and voice messages are
            // files to save for now.
            _ => {}
        }
        true
    }
}
