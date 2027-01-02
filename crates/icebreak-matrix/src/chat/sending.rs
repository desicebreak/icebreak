//! Sending, editing, forwarding and attaching to messages.
use super::*;

pub(super) fn check_text(body: &str) -> Result<(), &'static str> {
    if body.trim().is_empty() || body.len() > MAX_MESSAGE_BYTES {
        Err("Messages must contain text and be under 16 KB.")
    } else {
        Ok(())
    }
}

pub(super) async fn send(
    session: &Session,
    open: Option<&OpenRoom>,
    room: &str,
    body: &str,
    reply: Option<(&str, bool)>,
) -> Result<(), &'static str> {
    check_text(body)?;
    let timeline = writable(session, open, room).await?;
    let mut content = RoomMessageEventContentWithoutRelation::text_markdown(body);
    content.mentions = Some(mentioned(body));
    let queued = match reply {
        Some((item, ping)) => {
            let Some(TimelineEventItemId::EventId(event)) = parse_item(item) else {
                return Err("You can reply once that message has been sent.");
            };
            if ping {
                timeline.send_reply(content, event).await
            } else {
                // As send_reply does, without mentioning who's replied to.
                let reply = ReplyTo {
                    event_id: event,
                    enforce_thread: if timeline.is_threaded() {
                        EnforceThread::Threaded(ReplyWithinThread::Yes)
                    } else {
                        EnforceThread::MaybeThreaded
                    },
                    add_mentions: AddMentions::No,
                };
                let content = timeline
                    .room()
                    .make_reply_event(content, reply)
                    .await
                    .map_err(|_| "Icebreak could not find the message to reply to.")?;
                timeline.send(content.into()).await
            }
        }
        None => timeline.send(content.with_relation(None).into()).await,
    };
    queued.map_err(|_| "Icebreak could not queue this message. Your draft is kept.")?;
    // The queue owns the message now, including across restarts.
    let _ = timeline.room().clear_composer_draft(None).await;
    Ok(())
}

pub(super) async fn edit(
    session: &Session,
    open: Option<&OpenRoom>,
    room: &str,
    item: &str,
    body: &str,
) -> Result<(), &'static str> {
    check_text(body)?;
    let timeline = writable(session, open, room).await?;
    let id = parse_item(item).ok_or("This message can no longer be edited.")?;
    let mut content = RoomMessageEventContentWithoutRelation::text_markdown(body);
    content.mentions = Some(mentioned(body));
    timeline
        .edit(&id, EditedContent::RoomMessage(content))
        .await
        .map_err(|_| "This message can no longer be edited.")
}

/// The people a message's Markdown links to, as the composer's mentions do, so
/// they're mentioned on purpose and notified.
pub(super) fn mentioned(body: &str) -> Mentions {
    const LINK: &str = "](https://matrix.to/#/";
    let users = body.match_indices(LINK).filter_map(|(at, _)| {
        let rest = &body[at + LINK.len()..];
        UserId::parse(&rest[..rest.find(')')?]).ok()
    });
    Mentions::with_user_ids(users)
}

/// Forward a message's current content, without its reply or edit relations,
/// into another joined encrypted room, then `note` as a message of its own.
/// An attachment keeps its encrypted file, whose key travels inside the new,
/// encrypted event.
pub(super) async fn forward(
    session: &Session,
    open: Option<&OpenRoom>,
    room: &str,
    item: &str,
    target: &str,
    note: Option<String>,
) -> Result<(), ForwardFailure> {
    let target = forward_message(session, open, room, item, target)
        .await
        .map_err(|why| ForwardFailure::Forward(why.into()))?;
    let Some(note) = note else {
        return Ok(());
    };
    check_text(&note).map_err(|why| ForwardFailure::Note(why.into()))?;
    let mut content = RoomMessageEventContent::text_markdown(&note);
    content.mentions = Some(mentioned(&note));
    target
        .send_queue()
        .send(content.into())
        .await
        .map(|_| ())
        .map_err(|_| {
            ForwardFailure::Note(
                "Icebreak could not queue the message you added. Check your connection.".into(),
            )
        })
}

/// Queues a notification's answer in a room that needn't be open.
pub(super) async fn answer(
    session: &Session,
    client: &Client,
    room: &str,
    body: &str,
) -> Result<(), &'static str> {
    check_text(body)?;
    if !session.device_is_trusted().await.unwrap_or(false) {
        return Err(
            "Verify this device before sending. Use your recovery key or another Matrix client.",
        );
    }
    let room = OwnedRoomId::try_from(room)
        .ok()
        .and_then(|id| client.get_room(&id))
        .ok_or("That conversation is no longer joined.")?;
    if room.state() != matrix_sdk::RoomState::Joined || !room.encryption_state().is_encrypted() {
        return Err("Sending is available only in joined, encrypted rooms.");
    }
    let mut content = RoomMessageEventContent::text_markdown(body);
    content.mentions = Some(mentioned(body));
    room.send_queue()
        .send(content.into())
        .await
        .map(|_| ())
        .map_err(|_| "Icebreak could not queue the message. Check your connection and retry.")
}

/// Queues a copy of a message's current content in `target`, which it
/// gives back.
pub(super) async fn forward_message(
    session: &Session,
    open: Option<&OpenRoom>,
    room: &str,
    item: &str,
    target: &str,
) -> Result<matrix_sdk::Room, &'static str> {
    if !session.device_is_trusted().await.unwrap_or(false) {
        return Err(
            "Verify this device before forwarding. Use your recovery key or another Matrix client.",
        );
    }
    let timeline =
        active_timeline(open, room).ok_or("Open this conversation again, then retry.")?;
    let id = parse_item(item).ok_or("This message can't be forwarded.")?;
    let content = timeline
        .items()
        .await
        .iter()
        .filter_map(|item| item.as_event())
        .find(|event| event.identifier() == id)
        .and_then(|event| match event.content() {
            TimelineItemContent::MsgLike(content) => match &content.kind {
                MsgLikeKind::Message(message) => Some(message.msgtype().clone()),
                _ => None,
            },
            _ => None,
        })
        .ok_or("This message can't be forwarded.")?;
    let target = OwnedRoomId::try_from(target)
        .ok()
        .and_then(|id| timeline.room().client().get_room(&id))
        .ok_or("That conversation is no longer joined.")?;
    if target.state() != matrix_sdk::RoomState::Joined || !target.encryption_state().is_encrypted()
    {
        return Err("Forwarding is available only into joined, encrypted rooms.");
    }
    target
        .send_queue()
        .send(RoomMessageEventContent::new(content).into())
        .await
        .map_err(
            |_| "Icebreak could not queue the forwarded message. Check your connection and retry.",
        )?;
    Ok(target)
}

pub(super) fn mime_for(path: &Path) -> mime::Mime {
    let extension = path
        .extension()
        .map(|extension| extension.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "png" => mime::IMAGE_PNG,
        "jpg" | "jpeg" => mime::IMAGE_JPEG,
        "gif" => mime::IMAGE_GIF,
        "webp" => "image/webp"
            .parse()
            .unwrap_or(mime::APPLICATION_OCTET_STREAM),
        "txt" | "log" | "md" => mime::TEXT_PLAIN_UTF_8,
        "pdf" => mime::APPLICATION_PDF,
        "json" => mime::APPLICATION_JSON,
        "mp3" => "audio/mpeg"
            .parse()
            .unwrap_or(mime::APPLICATION_OCTET_STREAM),
        "ogg" | "opus" => "audio/ogg"
            .parse()
            .unwrap_or(mime::APPLICATION_OCTET_STREAM),
        "mp4" => "video/mp4"
            .parse()
            .unwrap_or(mime::APPLICATION_OCTET_STREAM),
        "webm" => "video/webm"
            .parse()
            .unwrap_or(mime::APPLICATION_OCTET_STREAM),
        "zip" => "application/zip"
            .parse()
            .unwrap_or(mime::APPLICATION_OCTET_STREAM),
        _ => mime::APPLICATION_OCTET_STREAM,
    }
}

pub(super) async fn attach(
    session: &Session,
    open: Option<&OpenRoom>,
    room: &str,
    path: &Path,
    name: String,
) -> Result<(), &'static str> {
    let timeline = writable(session, open, room).await?;
    let metadata = tokio::fs::metadata(path)
        .await
        .map_err(|_| "Icebreak could not read that file.")?;
    if !metadata.is_file() {
        return Err("Choose a file to send.");
    }
    if metadata.len() > MAX_ATTACHMENT_BYTES {
        return Err("Files must be 50 MB or smaller.");
    }
    let size = UInt::new(metadata.len());
    let mime = mime_for(Path::new(&name));
    let info = if mime.type_() == mime::IMAGE {
        let file = path.to_owned();
        let dimensions = tokio::task::spawn_blocking(move || {
            image::ImageReader::open(file)
                .ok()?
                .with_guessed_format()
                .ok()?
                .into_dimensions()
                .ok()
        })
        .await
        .ok()
        .flatten();
        AttachmentInfo::Image(BaseImageInfo {
            width: dimensions.and_then(|(width, _)| UInt::new(width.into())),
            height: dimensions.and_then(|(_, height)| UInt::new(height.into())),
            size,
            blurhash: None,
            is_animated: None,
        })
    } else {
        AttachmentInfo::File(BaseFileInfo { size })
    };
    // The send queue encrypts and uploads the file, survives restarts, and
    // shows a local echo until the server confirms it.
    // The SDK derives the public name from a file source. A renamed
    // attachment needs the SDK's explicit filename instead.
    let source = if path.file_name() == Some(name.as_ref()) {
        AttachmentSource::File(path.to_owned())
    } else {
        AttachmentSource::Data {
            bytes: tokio::fs::read(path)
                .await
                .map_err(|_| "Icebreak could not read that file.")?,
            filename: name,
        }
    };
    timeline
        .send_attachment(
            source,
            mime,
            AttachmentConfig {
                info: Some(info),
                ..Default::default()
            },
        )
        .use_send_queue()
        .await
        .map_err(|_| "Icebreak could not queue that file. Check that it is readable and retry.")
}
