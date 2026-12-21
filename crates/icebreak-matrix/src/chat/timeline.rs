//! The open timeline as the chat shows it, and what notifies.
use super::*;

/// A Matrix notification as Icebreak shows it: a new message the push rules say should
/// notify, sent by someone else since Icebreak started.
pub(super) async fn notification_of(
    notification: matrix_sdk::sync::Notification,
    room: &Room,
    client: &Client,
    started: matrix_sdk::ruma::MilliSecondsSinceUnixEpoch,
) -> Option<Notification> {
    use matrix_sdk::{
        deserialized_responses::RawAnySyncOrStrippedTimelineEvent,
        ruma::events::{AnySyncMessageLikeEvent, AnySyncTimelineEvent, SyncMessageLikeEvent},
    };
    if !notification
        .actions
        .iter()
        .any(|action| action.should_notify())
    {
        return None;
    }
    let RawAnySyncOrStrippedTimelineEvent::Sync(raw) = &notification.event else {
        return None;
    };
    let event = raw.deserialize().ok()?;
    if event.origin_server_ts() < started || client.user_id() == Some(event.sender()) {
        return None;
    }
    let AnySyncTimelineEvent::MessageLike(event) = event else {
        return None;
    };
    let body = match &event {
        AnySyncMessageLikeEvent::RoomMessage(SyncMessageLikeEvent::Original(message)) => {
            match &message.content.msgtype {
                MessageType::Image(_) => "Sent a picture".into(),
                MessageType::File(_) | MessageType::Video(_) | MessageType::Audio(_) => {
                    "Sent a file".into()
                }
                other => notification_text(other.body()),
            }
        }
        AnySyncMessageLikeEvent::RoomEncrypted(_) => "Encrypted message".into(),
        _ => return None,
    };
    let author = match room.get_member_no_sync(event.sender()).await {
        Ok(Some(member)) => member.name().to_owned(),
        _ => event.sender().to_string(),
    };
    Some(Notification {
        room: room.room_id().to_string(),
        author,
        author_id: event.sender().to_string(),
        message: String::new(),
        body,
        avatar: None,
        mention: notification
            .actions
            .iter()
            .any(|action| action.is_highlight()),
        ..Notification::default()
    })
}

pub(super) fn display_name(
    sender: &UserId,
    profile: &TimelineDetails<matrix_sdk_ui::timeline::Profile>,
) -> String {
    match profile {
        TimelineDetails::Ready(profile) => profile
            .display_name
            .clone()
            .unwrap_or_else(|| sender.to_string()),
        _ => sender.to_string(),
    }
}

/// Whether a message calls on `own` other than by replying: with @room,
/// or by its user ID in the text or a link to it in the formatted text, as
/// a mention pill is. A reply lists whom it answers in its mentions, so
/// those alone don't tell.
pub(super) fn calls_by_name(text: &matrix_sdk_ui::timeline::Message, own: &UserId) -> bool {
    let formatted = match text.msgtype() {
        MessageType::Text(content) => content.formatted.as_ref(),
        MessageType::Notice(content) => content.formatted.as_ref(),
        MessageType::Emote(content) => content.formatted.as_ref(),
        _ => None,
    };
    let own = own.as_str();
    // A matrix.to link may escape the ID's `@` and `:`.
    let escaped = own.replace('@', "%40").replace(':', "%3A");
    text.mentions().is_some_and(|mentions| mentions.room)
        || text.body().contains(own)
        || formatted.is_some_and(|formatted| {
            formatted.body.contains(own) || formatted.body.contains(&escaped)
        })
}

pub(super) fn reply_summary(content: &TimelineItemContent) -> Reply {
    let body = match content {
        TimelineItemContent::MsgLike(content) => match &content.kind {
            MsgLikeKind::Message(message) => match message.msgtype() {
                MessageType::Image(image) => {
                    return Reply {
                        has_image: true,
                        body: plain_snippet(image.caption().unwrap_or_default()),
                        ..Default::default()
                    };
                }
                MessageType::File(content) => content.filename().into(),
                _ => plain_snippet(message.body()),
            },
            MsgLikeKind::Redacted => "Message deleted".into(),
            MsgLikeKind::UnableToDecrypt(_) => "Encrypted message".into(),
            _ => "Message".into(),
        },
        _ => "Message".into(),
    };
    Reply {
        body,
        ..Default::default()
    }
}

pub(super) async fn publish_timeline(
    open: &mut OpenRoom,
    client: &Client,
    media: &UnboundedSender<(String, String, Option<Arc<Picture>>)>,
    events: &UnboundedSender<Event>,
) {
    let room = open.id().to_owned();
    let own = client.user_id().map(ToOwned::to_owned);
    let items = open.timeline.items().await;
    let mut messages = Vec::new();
    let mut wanted = HashSet::new();
    for item in items.iter() {
        let Some(event) = item.as_event() else {
            continue;
        };
        let TimelineItemContent::MsgLike(content) = event.content() else {
            continue;
        };
        let mut message = ChatMessage {
            id: item.unique_id().0.clone(),
            item: item_key(&event.identifier()),
            author: display_name(event.sender(), event.sender_profile()),
            sender: event.sender().to_string(),
            own: event.is_own(),
            // Push rules decide what mentions this account in Matrix.
            mentions_me: !event.is_own() && event.is_highlighted(),
            ..Default::default()
        };
        match &content.kind {
            MsgLikeKind::Message(text) => {
                message.edited = text.is_edited();
                match text.msgtype() {
                    MessageType::Text(content) => {
                        message.body.clone_from(&content.body);
                        message.formatted = content.formatted.is_some();
                    }
                    MessageType::Notice(content) => {
                        message.body.clone_from(&content.body);
                        message.formatted = content.formatted.is_some();
                    }
                    MessageType::Emote(content) => {
                        message.body = format!("{} {}", message.author, content.body);
                    }
                    MessageType::Image(content) => {
                        message.body = content.caption().unwrap_or_default().into();
                        let size = content
                            .info
                            .as_ref()
                            .and_then(|info| info.size)
                            .map(u64::from);
                        // Prefer the sender's thumbnail; it is encrypted like the file.
                        let source = content
                            .info
                            .as_ref()
                            .and_then(|info| info.thumbnail_source.clone())
                            .unwrap_or_else(|| content.source.clone());
                        let key = media_key(&source);
                        let visible = open.visible.contains(&message.item);
                        if visible {
                            wanted.insert(key.clone());
                        }
                        let cached = visible.then(|| open.pictures.get(&key).cloned()).flatten();
                        if visible && cached.is_none() && open.requested.insert(key.clone()) {
                            let client = client.clone();
                            let media = media.clone();
                            let room = room.clone();
                            let too_large = size
                                .is_some_and(|size| size > MAX_PREVIEW_DOWNLOAD_BYTES as u64)
                                && key == media_key(&content.source);
                            open.tasks.spawn(async move {
                                let picture = if too_large {
                                    None
                                } else {
                                    match media::content(
                                        &client,
                                        &source,
                                        MAX_PREVIEW_DOWNLOAD_BYTES,
                                    )
                                    .await
                                    {
                                        Ok(data) => tokio::task::spawn_blocking(move || {
                                            decode_preview(&data)
                                        })
                                        .await
                                        .ok()
                                        .flatten()
                                        .map(Arc::new),
                                        _ => None,
                                    }
                                };
                                let _ = media.send((room, key, picture));
                            });
                        }
                        let dimensions = content.info.as_ref().and_then(|info| {
                            let side = |side: Option<UInt>| u32::try_from(u64::from(side?)).ok();
                            Some((side(info.width)?, side(info.height)?))
                        });
                        message.attachments = vec![Attachment {
                            name: content.filename().into(),
                            size,
                            image: true,
                            dimensions,
                            preview_failed: matches!(cached, Some(None)),
                            placement: Placement::Message,
                            from_embed: false,
                            gif: None,
                            url: None,
                            spoiler: false,
                            video: false,
                            audio: false,
                            preview: cached.flatten(),
                            description: None,
                        }];
                    }
                    MessageType::File(content) => {
                        message.body = content.caption().unwrap_or_default().into();
                        message.attachments = vec![Attachment {
                            name: content.filename().into(),
                            size: content
                                .info
                                .as_ref()
                                .and_then(|info| info.size)
                                .map(u64::from),
                            image: false,
                            dimensions: None,
                            preview: None,
                            preview_failed: false,
                            placement: Placement::Message,
                            from_embed: false,
                            gif: None,
                            url: None,
                            spoiler: false,
                            video: false,
                            audio: false,
                            description: None,
                        }];
                    }
                    MessageType::Video(content) => {
                        message.body = content.caption().unwrap_or_default().into();
                        message.attachments = vec![Attachment {
                            name: content.filename().into(),
                            size: content
                                .info
                                .as_ref()
                                .and_then(|info| info.size)
                                .map(u64::from),
                            image: false,
                            dimensions: None,
                            preview: None,
                            preview_failed: false,
                            placement: Placement::Message,
                            from_embed: false,
                            gif: None,
                            url: None,
                            spoiler: false,
                            video: false,
                            audio: false,
                            description: None,
                        }];
                    }
                    MessageType::Audio(content) => {
                        message.body = content.caption().unwrap_or_default().into();
                        message.attachments = vec![Attachment {
                            name: content.filename().into(),
                            size: content
                                .info
                                .as_ref()
                                .and_then(|info| info.size)
                                .map(u64::from),
                            image: false,
                            dimensions: None,
                            preview: None,
                            preview_failed: false,
                            placement: Placement::Message,
                            from_embed: false,
                            gif: None,
                            url: None,
                            spoiler: false,
                            video: false,
                            audio: false,
                            description: None,
                        }];
                    }
                    _ => text.body().clone_into(&mut message.body),
                }
            }
            MsgLikeKind::UnableToDecrypt(_) => {
                message.body = "Unable to decrypt. Recover your keys to read this message.".into();
            }
            MsgLikeKind::Redacted => {
                message.body = "Message deleted".into();
                message.deleted = true;
            }
            _ => continue,
        }
        if let Some(reply) = &content.in_reply_to {
            let item = Some(format!("e:{}", reply.event_id));
            message.reply = Some(match &reply.event {
                TimelineDetails::Ready(embedded) => {
                    message.replies_to_me =
                        !message.own && own.as_deref() == Some(&*embedded.sender);
                    // A reply names whom it answers in its mentions, which
                    // highlights it; it stays a mention only when its text
                    // names them too.
                    if message.replies_to_me && message.mentions_me {
                        message.mentions_me = matches!(&content.kind,
                            MsgLikeKind::Message(text) if own.as_deref().is_some_and(|own| calls_by_name(text, own)));
                    }
                    Reply {
                        author: display_name(&embedded.sender, &embedded.sender_profile),
                        item,
                        ..reply_summary(&embedded.content)
                    }
                }
                TimelineDetails::Error(_) => Reply {
                    body: "The original message could not be loaded.".into(),
                    item,
                    ..Default::default()
                },
                _ => {
                    if open.requested.insert(reply.event_id.to_string()) {
                        let timeline = open.timeline.clone();
                        let event = reply.event_id.clone();
                        // The timeline publishes the details as an update when they arrive.
                        open.tasks.spawn(async move {
                            let _ = timeline.fetch_details_for_event(&event).await;
                        });
                    }
                    Reply {
                        body: "Loading the original message...".into(),
                        item,
                        ..Default::default()
                    }
                }
            });
        }
        message.reactions = event
            .reactions()
            .iter()
            .map(|(key, senders)| Reaction {
                key: key.clone(),
                count: senders.len(),
                mine: own.as_ref().is_some_and(|own| senders.contains_key(own)),
            })
            .collect();
        message.delivery = match event.send_state() {
            Some(EventSendState::NotSentYet { .. }) => Delivery::Sending,
            Some(EventSendState::SendingFailed {
                is_recoverable: true,
                ..
            }) => Delivery::Waiting,
            Some(EventSendState::SendingFailed { .. }) => Delivery::Failed,
            Some(EventSendState::Sent { .. }) | None => Delivery::Sent,
        };
        let readable = !message.deleted && !matches!(content.kind, MsgLikeKind::UnableToDecrypt(_));
        message.can_reply = readable && event.can_be_replied_to();
        message.can_edit = readable && event.is_editable();
        message.can_delete = !message.deleted && message.own;
        message.can_react = readable;
        message.can_forward = readable
            && matches!(content.kind, MsgLikeKind::Message(_))
            && event.event_id().is_some();
        let seconds: u64 = event.timestamp().as_secs().into();
        message.time = icebreak_text::clock::time(seconds);
        message.timestamp = seconds;
        messages.push(Arc::new(message));
    }
    // A window of older messages doesn't read the room; the newest do.
    let unread = !open.focused && open.timeline.room().num_unread_messages() > 0;
    open.pictures.retain(|key, _| wanted.contains(key));
    // Reply details use this same set; keep their event ids as well.
    open.requested
        .retain(|key| wanted.contains(key) || key.starts_with('$'));
    while open.tasks.try_join_next().is_some() {}
    let _ = events.send(Event::Room(RoomEvent::Timeline { room, messages }));
    if unread {
        // Showing a conversation reads it; the receipt stays on this account's devices too.
        let timeline = open.timeline.clone();
        open.tasks.spawn(async move {
            let _ = timeline.mark_as_read(ReceiptType::Read).await;
        });
    }
}
