//! An item's attachment: the picture to view and the file to save.
use super::*;

/// The media source and display name of an item's attachment.
pub(super) fn attachment_source(item: &EventTimelineItem) -> Option<(MediaSource, String)> {
    let TimelineItemContent::MsgLike(content) = item.content() else {
        return None;
    };
    let MsgLikeKind::Message(message) = &content.kind else {
        return None;
    };
    match message.msgtype() {
        MessageType::Image(content) => Some((content.source.clone(), content.filename().into())),
        MessageType::File(content) => Some((content.source.clone(), content.filename().into())),
        MessageType::Video(content) => Some((content.source.clone(), content.filename().into())),
        MessageType::Audio(content) => Some((content.source.clone(), content.filename().into())),
        _ => None,
    }
}

/// The full-size source of an item's image.
pub(super) fn image_source(item: &EventTimelineItem) -> Option<MediaSource> {
    let TimelineItemContent::MsgLike(content) = item.content() else {
        return None;
    };
    let MsgLikeKind::Message(message) = &content.kind else {
        return None;
    };
    match message.msgtype() {
        MessageType::Image(content) => Some(content.source.clone()),
        _ => None,
    }
}

/// Downloads an item's image and decodes it for the viewer, in the open
/// room's tasks, so closing the room cancels it.
pub(super) async fn view_image(
    client: &Client,
    open: &mut Option<OpenRoom>,
    request: u64,
    room: String,
    item: String,
    index: usize,
    events: &UnboundedSender<Event>,
) {
    let source = match (active_timeline(open.as_ref(), &room), parse_item(&item)) {
        (Some(timeline), Some(id)) if index == 0 => timeline
            .items()
            .await
            .iter()
            .filter_map(|item| item.as_event())
            .find(|event| event.identifier() == id)
            .and_then(image_source),
        _ => None,
    };
    let (Some(open), Some(source)) = (open.as_mut(), source) else {
        let _ = events.send(Event::Media(MediaEvent::Image {
            request,
            room,
            item,
            index,
            picture: Err("This image is no longer available."),
        }));
        return;
    };
    let (client, events) = (client.clone(), events.clone());
    open.tasks.spawn(async move {
        let picture = match media::content(&client, &source, MAX_PREVIEW_DOWNLOAD_BYTES).await {
            Ok(data) => tokio::task::spawn_blocking(move || decode_view(&data))
                .await
                .ok()
                .flatten()
                .map(Arc::new)
                .ok_or("Icebreak can't show this image. Save it to open it elsewhere."),
            Err(media::Failed::TooLarge) => {
                Err("This image is too large to show here. Save it to open it elsewhere.")
            }
            Err(_) => {
                Err("Icebreak couldn't download this image. Check your connection and try again.")
            }
        };
        let _ = events.send(Event::Media(MediaEvent::Image {
            request,
            room,
            item,
            index,
            picture,
        }));
    });
}

pub(super) async fn save_attachment(
    client: &Client,
    open: Option<&OpenRoom>,
    room: &str,
    item: &str,
    path: &Path,
) -> Result<(), &'static str> {
    let timeline =
        active_timeline(open, room).ok_or("Open this conversation again, then retry.")?;
    let id = parse_item(item).ok_or("This file is no longer available.")?;
    let source = timeline
        .items()
        .await
        .iter()
        .filter_map(|item| item.as_event())
        .find(|event| event.identifier() == id)
        .and_then(attachment_source)
        .map(|(source, _)| source)
        .ok_or("This file is no longer available.")?;
    media::save(client, &source, MAX_SAVE_BYTES, path)
        .await
        .map_err(|failed| match failed {
            media::Failed::TooLarge => "This file is larger than Icebreak saves.",
            media::Failed::Write => {
                "Icebreak could not write the file there. Choose another folder."
            }
            media::Failed::Download | media::Failed::Decrypt => {
                "Icebreak could not download or decrypt this file. Check your connection and retry."
            }
        })
}

/// The largest attachment Icebreak saves. It goes to disk as it arrives; a
/// sender can't make it larger by saying it's small.
pub(super) const MAX_SAVE_BYTES: u64 = 4 << 30;

pub(super) fn media_key(source: &MediaSource) -> String {
    match source {
        MediaSource::Plain(uri) => uri.to_string(),
        MediaSource::Encrypted(file) => file.url.to_string(),
    }
}
