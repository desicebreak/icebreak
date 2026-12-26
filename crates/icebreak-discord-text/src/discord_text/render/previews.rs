use icebreak_discord_api::api::{Refused, TooLarge};
use icebreak_model::{chat::MAX_VIEW_DOWNLOAD_BYTES, density};

use super::*;

/// Gives `found`, as [`found`] made them from `messages`, the previews of
/// their first [`icebreak_model::chat::FOUND_PICTURES`] pictures each, as the timeline shows
/// them: from the previews the recent channels share, or downloaded a few
/// at a time. One that can't be had is marked so.
pub(in super::super) async fn with_previews(
    discord: &Discord,
    previews: &SharedPreviews,
    messages: &[Message],
    found: &mut [ChatMessage],
) {
    use futures_util::StreamExt;
    let mut wanted = Vec::new();
    for (at, (message, found)) in messages.iter().zip(&*found).enumerate() {
        let shown = message
            .attachments
            .iter()
            .filter(|attachment| attachment.shown == Shown::Message);
        wanted.extend(
            shown
                .zip(&found.attachments)
                .enumerate()
                .filter(|(_, (_, attachment))| attachment.image || attachment.video)
                .filter_map(|(index, (attachment, _))| {
                    Some((at, index, attachment.preview_url.clone()?))
                })
                .take(icebreak_model::chat::FOUND_PICTURES),
        );
    }
    let cached = |url: &str| {
        previews
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(url)
    };
    let came: Vec<_> = futures_util::stream::iter(wanted)
        .map(|(at, index, url)| async move {
            if let Some(picture) = cached(&url) {
                return (at, index, Some(picture));
            }
            let picture = preview(discord, &url, false).await;
            if let Some(picture) = &picture {
                previews
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .insert(url, picture.clone());
            }
            (at, index, picture)
        })
        .buffer_unordered(4)
        .collect()
        .await;
    for (at, index, picture) in came {
        let attachment = &mut found[at].attachments[index];
        attachment.preview_failed = picture.is_none();
        attachment.preview = picture;
    }
}

/// A picture downloaded and decoded at the timeline's preview size: tried
/// until it comes when `patient`, for one that nothing else waits behind.
pub(in super::super) async fn preview(
    discord: &Discord,
    url: &str,
    patient: bool,
) -> Option<Arc<Picture>> {
    // A sticker is decoded at the size a message shows it, as Discord draws
    // it, whatever the timeline's preview size is.
    let size = if icebreak_discord_proto::ready::is_sticker(url) {
        let side = icebreak_discord_proto::stickers::MESSAGE_SIZE;
        (side, side)
    } else {
        (
            density::pixels(icebreak_model::chat::PREVIEW_WIDTH),
            density::pixels(icebreak_model::chat::PREVIEW_HEIGHT),
        )
    };
    if let Some(picture) = cached_still(url, size).await {
        return Some(picture);
    }
    let get = async |url: &str| {
        if patient {
            let limit = MAX_PREVIEW_DOWNLOAD_BYTES;
            discord.download_patiently(url, limit).await
        } else {
            discord.download(url, MAX_PREVIEW_DOWNLOAD_BYTES).await
        }
    };
    let data = match get(url).await {
        // A moving picture too large for a preview shows as a still.
        Err(error) if error.is::<TooLarge>() && url.contains("width=") => {
            get(&format!("{url}&format=webp")).await
        }
        came => came,
    }
    .inspect_err(|error| {
        tracing::debug!(error = format!("{error:#}"), "could not download a preview");
    })
    .ok()?;
    let url = url.to_owned();
    tokio::task::spawn_blocking(move || decode(&url, &data, size))
        .await
        .ok()
        .flatten()
        .map(Arc::new)
}

/// The picture the viewer shows large, from the first of `sources` it can be
/// had from, or why it can't be from any.
pub(in super::super) async fn full(
    discord: &Discord,
    sources: Vec<String>,
) -> Result<Arc<Picture>, &'static str> {
    let size = (
        icebreak_model::chat::VIEW_WIDTH,
        icebreak_model::chat::VIEW_HEIGHT,
    );
    let mut gone = true;
    for (source, url) in sources.into_iter().enumerate() {
        if let Some(kept) = cached_still(&url, size).await {
            return Ok(kept);
        }
        let error = match discord.download_wanted(&url, MAX_VIEW_DOWNLOAD_BYTES).await {
            Ok(data) => {
                let picture = tokio::task::spawn_blocking(move || decode(&url, &data, size))
                    .await
                    .ok()
                    .flatten();
                if let Some(picture) = picture {
                    return Ok(Arc::new(picture));
                }
                anyhow::anyhow!("it isn't a picture Icebreak reads")
            }
            Err(error) => error,
        };
        gone &= error.downcast_ref::<Refused>().is_some_and(Refused::gone);
        // The address stays out of the log: it names the attachment.
        tracing::warn!(
            error = format!("{error:#}"),
            source,
            "could not get an image to view from here"
        );
    }
    Err(if gone {
        "Discord no longer has this image."
    } else {
        "Icebreak can't show this image. Save it to open it elsewhere."
    })
}

/// Private previews have a seekable encrypted cache. The decoder only
/// needs one decrypted chunk at a time. On a miss or an animation, the
/// regular download path handles the file, including its frame index.
pub(in super::super) async fn cached_still(
    url: &str,
    (width, height): (u32, u32),
) -> Option<Arc<Picture>> {
    if icebreak_discord_proto::ready::is_sticker(url) {
        return None;
    }
    let url = url.to_owned();
    tokio::task::spawn_blocking(move || {
        let reader = icebreak_discord_api::cache::open_picture(&url, MAX_PREVIEW_DOWNLOAD_BYTES)?;
        icebreak_media::decoders::read_still(std::io::BufReader::new(reader), width, height)
            .map(Arc::new)
    })
    .await
    .ok()?
}

/// A picture downloaded from `url`, decoded to fit `width` by `height`: as
/// Lottie when `url` is a Lottie sticker's, which nothing else is.
pub(in super::super) fn decode(
    url: &str,
    data: &[u8],
    (width, height): (u32, u32),
) -> Option<Picture> {
    let picture = if icebreak_discord_proto::ready::lottie_sticker(url) {
        icebreak_media::decoders::decode_lottie(data, width, height)
    } else {
        icebreak_media::decoders::decode_picture(data, width, height)
    };
    picture.map(|picture| crate::discord::read_kept(url, picture))
}

/// Messages found in a room, as [`found`] shows them, with the room's server.
pub(in super::super) fn found_in(
    discord: &Discord,
    room: &str,
    messages: &[Message],
) -> Vec<ChatMessage> {
    let snapshot = discord.snapshots().borrow().clone();
    let server = discord::parse_room(room)
        .and_then(|(guild, _)| snapshot.servers.iter().find(|server| server.id == guild))
        .map(|server| &*server.server);
    messages
        .iter()
        .map(|message| found(discord, server, message))
        .collect()
}

/// This account's recent mentions, as [`found`] shows them, each with its
/// room: in the server its message says, or with
/// [`icebreak_discord_proto::ready::PRIVATE`] a DM. A message without a server is
/// looked up in each server's channels; threads list under their own id.
/// What calls on this account is worked out as the timeline works it out,
/// so a reply that pings it counts as well as a mention by name: the
/// reply's `<@id>` lives in its metadata rather than its text, which the
/// Mentions tab would otherwise miss.
pub(in super::super) fn mentioned(
    discord: &Discord,
    messages: &[Message],
) -> Vec<(String, ChatMessage)> {
    let snapshot = discord.snapshots().borrow().clone();
    let me = snapshot.user_id.as_deref().unwrap_or_default();
    messages
        .iter()
        .map(|message| {
            let guild = message
                .guild_id
                .as_deref()
                .or_else(|| {
                    snapshot
                        .servers
                        .iter()
                        .find(|server| server.server.channel(&message.channel_id).is_some())
                        .map(|server| server.id.as_str())
                })
                .unwrap_or(icebreak_discord_proto::ready::PRIVATE);
            let marked = snapshot.servers.iter().find(|server| server.id == guild);
            let server = marked.map(|marked| &*marked.server);
            let mut shown = found(discord, server, message);
            let marks = marked.map(|marked| &*marked.marks);
            shown.mentions_me = message.names_me(me, marks);
            shown.replies_to_me = message.replies_to(me);
            (discord::room_id(guild, &message.channel_id), shown)
        })
        .collect()
}

/// Messages a search found in a server, or with [`icebreak_discord_proto::ready::PRIVATE`]
/// in DMs, as [`found`] shows them, each with its room.
pub(in super::super) fn hits_in(
    discord: &Discord,
    guild: &str,
    messages: &[Message],
    threads: &[(String, String, Option<String>)],
) -> Vec<SearchHit> {
    let snapshot = discord.snapshots().borrow().clone();
    let server = snapshot
        .servers
        .iter()
        .find(|server| server.id == guild)
        .map(|server| &*server.server);
    messages
        .iter()
        .map(|message| SearchHit {
            room: discord::room_id(guild, &message.channel_id),
            message: found(discord, server, message),
            thread: threads
                .iter()
                .find(|(id, ..)| *id == message.channel_id)
                .map(|(_, name, parent)| {
                    let parent = parent
                        .as_deref()
                        .map(|parent| discord::room_id(guild, parent));
                    (name.clone(), parent)
                }),
        })
        .collect()
}
