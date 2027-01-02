use super::*;

/// The picture in `file` for the picker, which on a desktop holds it from then
/// on: packed until it's drawn.
pub(super) fn decode_held(file: &std::path::Path, width: u32, height: u32) -> Option<Picture> {
    let picture = icebreak_media::decoders::decode_picture_at(file, width, height)?;
    icebreak_memory::used(picture.width, picture.height);
    Some(if icebreak_model::chat::HOLDS_EXPRESSIONS {
        icebreak_media::decoders::pack(picture)
    } else {
        picture
    })
}

/// The GIF picture at `url`, fit to `width` by `height`.
pub(super) async fn picture(
    discord: &Discord,
    url: &str,
    width: u32,
    height: u32,
    cancelled: &watch::Receiver<bool>,
) -> Option<Picture> {
    // The home's pictures are fetched ahead into the home's cache, and its tiles
    // read them from there.
    let lookup = url.to_owned();
    let kept =
        tokio::task::spawn_blocking(move || icebreak_discord_api::cache::kept_gif_home(&lookup))
            .await
            .ok()
            .flatten();
    if *cancelled.borrow() {
        return None;
    }
    if let Some(kept) = kept {
        return tokio::task::spawn_blocking(move || decode_held(&kept, width, height))
            .await
            .ok()
            .flatten();
    }
    // Let the few downloads already started finish. This preserves the
    // shared cache and keeps a fast scroll from opening a new connection
    // every time it cancels a tile before the server responds.
    match discord.download(url, MAX_GIF_BYTES).await {
        Ok(_) if *cancelled.borrow() => None,
        Ok(data) => tokio::task::spawn_blocking(move || {
            icebreak_media::decoders::decode_picture(&data, width, height)
        })
        .await
        .ok()
        .flatten(),
        Err(error) => {
            tracing::debug!(%error, %url, "could not download a GIF");
            None
        }
    }
}

/// A favourite GIF's picture, from the thumbnail kept of it, which this
/// makes the first time; its frames read from the file as they show.
pub(super) async fn favorite_picture(
    discord: &Discord,
    url: &str,
    width: u32,
    height: u32,
    cancelled: &mut watch::Receiver<bool>,
) -> Option<Picture> {
    let lookup = url.to_owned();
    let tile = cancelled.clone();
    let kept = tokio::task::spawn_blocking(move || {
        icebreak_discord_api::cache::kept_gif(&lookup).map(|path| {
            if *tile.borrow() {
                return None;
            }
            decode_held(&path, width, height)
        })
    })
    .await
    .ok()?;
    if let Some(picture) = kept {
        return picture;
    }
    if *cancelled.borrow() {
        return None;
    }
    let source = signed(discord, url).await;
    let download = download_gif(discord, &source, MAX_FAVORITE_BYTES, MAX_FAVORITE_BYTES)
        .await
        .ok()?;
    let path = make_thumbnail(url, download, width, cancelled).await?;
    if *cancelled.borrow() {
        return None;
    }
    tokio::task::spawn_blocking(move || decode_held(&path, width, height))
        .await
        .ok()?
}

/// The most a favourite's picture downloads to make its thumbnail from:
/// Tenor's full-size GIFs took up to 24 MB.
pub(super) const MAX_FAVORITE_BYTES: u64 = 40 * 1024 * 1024;
/// A favourite's picture this small, or a video, is its own thumbnail. A
/// small GIF keeps its transparency, which VP9 can't.
pub(super) const KEPT_AS_IS: u64 = 256 * 1024;
/// A picture no thumbnail could be made of is kept if it's no larger, and a
/// start fetches a favourite's video ahead if it's no larger.
pub(super) const KEPT_UNMADE: u64 = 8 * 1024 * 1024;

/// Why [`download_gif`] has no file to give.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NoDownload {
    TooLarge,
    RateLimited,
    Gone,
    /// The host answered with an error that isn't of the connection.
    Refused,
    Failed,
}

impl NoDownload {
    pub(super) fn of(error: &anyhow::Error) -> Self {
        use icebreak_discord_api::api::{Refused, TooLarge};
        let refused = error.downcast_ref::<Refused>();
        if error.is::<TooLarge>() {
            Self::TooLarge
        } else if refused.is_some_and(Refused::rate_limited) {
            Self::RateLimited
        } else if refused.is_some_and(Refused::gone) {
            Self::Gone
        } else if refused.is_some() {
            Self::Refused
        } else {
            Self::Failed
        }
    }
}

/// `url`, signed again when it's an attached file's, whose signature runs out.
async fn signed(discord: &Discord, url: &str) -> String {
    if icebreak_discord_proto::gifs::attached(url) {
        match discord.sign_attachment(url).await {
            Ok(Some(fresh)) => return fresh,
            Ok(None) => {}
            Err(error) => tracing::debug!(%error, "could not sign a favourite GIF's address"),
        }
    }
    url.to_owned()
}

/// Whether the picture in `file` moves, off the runtime's threads.
async fn moves(file: PathBuf) -> bool {
    tokio::task::spawn_blocking(move || {
        icebreak_media::decoders::decode_picture_at(&file, 16, 16)
            .is_some_and(|picture| picture.animation.is_some())
    })
    .await
    .unwrap_or(false)
}

/// Downloads the GIF at `url` to a new file: Tenor's small MP4 when it's
/// Tenor's, or a small one Discord's proxy makes, up to `small_limit`, or
/// else the picture itself, up to `limit`. A host answering 429 isn't asked
/// for the others.
pub(super) async fn download_gif(
    discord: &Discord,
    url: &str,
    small_limit: u64,
    limit: u64,
) -> Result<PathBuf, NoDownload> {
    use std::io::Seek;
    let target = url.to_owned();
    let (download, mut file) =
        tokio::task::spawn_blocking(move || icebreak_discord_api::cache::gif_download(&target))
            .await
            .ok()
            .flatten()
            .ok_or(NoDownload::Failed)?;
    let video = icebreak_discord_proto::gifs::small_video(url);
    let resized = icebreak_discord_proto::gifs::resized(url);
    let mut end = NoDownload::Failed;
    for (source, limit) in video
        .into_iter()
        .map(|video| (video, small_limit))
        .chain(resized.clone().map(|small| (small, small_limit)))
        .chain([(url.to_owned(), limit)])
    {
        if file.set_len(0).and_then(|()| file.rewind()).is_err() {
            break;
        }
        match discord.download_into(&source, &mut file, limit).await {
            // The proxy may answer with a still of what it can't make move.
            Ok(_) if Some(&source) == resized.as_ref() && !moves(download.clone()).await => {}
            Ok(_) => return Ok(download),
            Err(error) => {
                tracing::debug!(%error, %source, "could not download a GIF");
                end = NoDownload::of(&error);
                if end == NoDownload::RateLimited {
                    break;
                }
            }
        }
    }
    drop(file);
    let _ = std::fs::remove_file(&download);
    Err(end)
}

/// At most two favourite thumbnails are encoded at once, so opening the picker
/// doesn't saturate every CPU core.
pub(super) static THUMBNAIL_TURNS: Semaphore = Semaphore::const_new(2);

/// Makes the thumbnail of the favourite whose picture is at `url`, for tiles
/// `width` wide, from what [`download_gif`] downloads.
pub(super) async fn make_thumbnail(
    url: &str,
    download: PathBuf,
    width: u32,
    cancelled: &mut watch::Receiver<bool>,
) -> Option<PathBuf> {
    let turn = async { THUMBNAIL_TURNS.acquire().await.ok() };
    let permit = unless_cancelled(turn, cancelled).await;
    let url = url.to_owned();
    tokio::task::spawn_blocking(move || {
        let made = permit.and_then(|_turn| thumbnail(&url, &download, width));
        let _ = std::fs::remove_file(&download);
        made
    })
    .await
    .ok()?
}
