use super::*;

/// What one favourite's fetching ahead came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ahead {
    AlreadyKept,
    /// An earlier start found it too large, or gone.
    Skipped,
    /// Kept, at this many bytes.
    Fetched(u64),
    /// Larger than is cheap to keep: a tile makes its thumbnail.
    LeftForTile,
    Gone,
    RateLimited,
    Failed,
}

/// What a start's fetching ahead came to, which the log reports.
#[derive(Default)]
pub(super) struct FetchedAhead {
    pub(super) already_kept: usize,
    pub(super) skipped: usize,
    pub(super) fetched: usize,
    pub(super) bytes: u64,
    pub(super) left_for_tiles: usize,
    pub(super) gone: usize,
    pub(super) rate_limited: usize,
    pub(super) failed: usize,
}

impl FetchedAhead {
    pub(super) fn count(&mut self, ahead: Ahead) {
        match ahead {
            Ahead::AlreadyKept => self.already_kept += 1,
            Ahead::Skipped => self.skipped += 1,
            Ahead::Fetched(size) => {
                self.fetched += 1;
                self.bytes += size;
            }
            Ahead::LeftForTile => self.left_for_tiles += 1,
            Ahead::Gone => self.gone += 1,
            Ahead::RateLimited => self.rate_limited += 1,
            Ahead::Failed => self.failed += 1,
        }
    }
}

/// Whether the address at `url` names a video, whose file is its own thumbnail
/// however large: most favourites' are Discord's proxy of one.
pub(super) fn names_video(url: &str) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or_default();
    path.ends_with(".mp4") || path.ends_with(".webm")
}

/// Keep medium-sized originals on unmetered desktops without starting
/// an encoder for every favourite. Phone tiles keep the smaller threshold.
const ORIGINAL_LIMIT: u64 = if icebreak_discord_api::media_policy::PHONE {
    KEPT_AS_IS
} else {
    1024 * 1024
};

pub(super) async fn fetch_favorite_ahead(
    discord: &Discord,
    url: &str,
    retries: Arc<std::sync::atomic::AtomicUsize>,
) -> Ahead {
    use icebreak_discord_api::cache::{gif_ahead_skipped, has_gif, skip_gif_ahead};
    let known = url.to_owned();
    let found = tokio::task::spawn_blocking(move || {
        if has_gif(&known) {
            Some(Ahead::AlreadyKept)
        } else {
            gif_ahead_skipped(&known, &retries).then_some(Ahead::Skipped)
        }
    })
    .await;
    if let Ok(Some(found)) = found {
        return found;
    }
    if icebreak_discord_api::media_policy::current().gifs == 0 {
        return Ahead::Skipped;
    }
    let limit = if names_video(url) {
        KEPT_UNMADE
    } else {
        ORIGINAL_LIMIT
    };
    let download = match download_gif(discord, url, KEPT_UNMADE, limit).await {
        Ok(download) => download,
        Err(NoDownload::TooLarge) => {
            skip_gif_ahead(url);
            return Ahead::LeftForTile;
        }
        Err(NoDownload::Gone) => {
            skip_gif_ahead(url);
            return Ahead::Gone;
        }
        Err(NoDownload::RateLimited) => return Ahead::RateLimited,
        Err(NoDownload::Failed) => return Ahead::Failed,
    };
    let url = url.to_owned();
    tokio::task::spawn_blocking(move || {
        let ahead = match std::fs::metadata(&download).map(|file| file.len()) {
            Ok(size) if size > ORIGINAL_LIMIT && !is_own_thumbnail(&download, size) => {
                skip_gif_ahead(&url);
                Ahead::LeftForTile
            }
            Ok(size) => icebreak_discord_api::cache::keep_gif(
                &url,
                icebreak_discord_api::cache::KeptGif::File(&download),
            )
            .map_or(Ahead::Failed, |_| Ahead::Fetched(size)),
            Err(_) => Ahead::Failed,
        };
        let _ = std::fs::remove_file(&download);
        ahead
    })
    .await
    .unwrap_or(Ahead::Failed)
}

/// Whether the picture in `file`, `size` bytes, needs no thumbnail made of it.
pub(super) fn is_own_thumbnail(file: &std::path::Path, size: u64) -> bool {
    let mut start = [0; 8];
    size <= KEPT_AS_IS
        || std::fs::File::open(file)
            .and_then(|mut opened| std::io::Read::read_exact(&mut opened, &mut start))
            .is_ok_and(|()| icebreak_media::video::is_video(&start))
}

/// Keeps the home's pictures at `urls`, each trending term's first GIF, so its
/// tiles animate from the disk, and lets go of those it no longer offers.
pub(super) async fn keep_home_pictures(
    discord: &Discord,
    mut urls: Vec<String>,
    events: &UnboundedSender<Event>,
) {
    urls.retain(|url| !url.is_empty());
    urls.sort_unstable();
    urls.dedup();
    let Ok(urls) = tokio::task::spawn_blocking(move || {
        icebreak_discord_api::cache::retain_gif_home(&urls);
        urls
    })
    .await
    else {
        return;
    };
    let workers = tokio::select! {
        budget = icebreak_discord_api::media_policy::unmetered() => budget.gifs,
        _ = events.closed() => return,
    };
    let turns = Arc::new(tokio::sync::Semaphore::new(workers));
    for url in urls {
        let Ok(turn) = turns.clone().acquire_owned().await else {
            return;
        };
        tokio::select! {
            _ = icebreak_discord_api::media_policy::unmetered() => {}
            _ = events.closed() => return,
        }
        let discord = discord.clone();
        tokio::spawn(async move {
            let _turn = turn;
            keep_home_picture(&discord, &url).await;
        });
    }
}

/// The home Discord last answered, as the picker shows it.
pub(super) fn kept_home(
    home: &icebreak_discord_api::cache::KeptHome,
) -> (Vec<GifCategory>, Option<Gif>) {
    let categories = home
        .terms
        .iter()
        .map(|term| GifCategory {
            name: term.name.clone(),
            src: term.src.clone(),
        })
        .collect();
    let preview = home.preview.as_ref().map(|kept| Gif {
        id: kept.id.clone(),
        url: kept.url.clone(),
        src: kept.src.clone(),
        gif_src: kept.gif_src.clone(),
        width: kept.width,
        height: kept.height,
    });
    (categories, preview)
}

/// One of the home's GIFs as it is kept.
pub(super) fn kept_gif(
    gif: &icebreak_discord_proto::gifs::Gif,
) -> icebreak_discord_api::cache::KeptHomeGif {
    icebreak_discord_api::cache::KeptHomeGif {
        id: gif.id.clone(),
        url: gif.url.clone(),
        src: gif.src.clone(),
        gif_src: gif.gif_src.clone(),
        width: gif.width,
        height: gif.height,
    }
}

/// The time now, in Unix milliseconds.
pub(super) fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_millis() as u64)
        .unwrap_or_default()
}

/// Keeps the home's picture at `url` in the home's own cache, unless it's there
/// already.
pub(super) async fn keep_home_picture(discord: &Discord, url: &str) -> Option<()> {
    let known = url.to_owned();
    let kept =
        tokio::task::spawn_blocking(move || icebreak_discord_api::cache::kept_gif_home(&known))
            .await
            .ok()?;
    if kept.is_some() || icebreak_discord_api::media_policy::current().gifs == 0 {
        return None;
    }
    let limit = MAX_GIF_BYTES as u64;
    let download = download_gif(discord, url, limit, limit).await.ok()?;
    let url = url.to_owned();
    tokio::task::spawn_blocking(move || {
        let kept = icebreak_discord_api::cache::keep_gif_home(&url, &download);
        let _ = std::fs::remove_file(&download);
        kept.map(|_| ())
    })
    .await
    .ok()?
}

/// Keeps the picture downloaded to `download` as the favourite's thumbnail:
/// itself when it's a video or small, and otherwise a VP9 WebM of it at
/// `width`, a tenth of a WebP's size.
pub(super) fn thumbnail(url: &str, download: &std::path::Path, width: u32) -> Option<PathBuf> {
    use icebreak_discord_api::cache::{KeptGif, keep_gif};
    let size = std::fs::metadata(download).ok()?.len();
    if is_own_thumbnail(download, size) {
        return keep_gif(url, KeptGif::File(download));
    }
    let made =
        icebreak_media::decoders::decode_picture_at(download, width, width.saturating_mul(4))
            .and_then(|picture| icebreak_media::clip::thumbnail(&picture));
    match made {
        Some(webm) => keep_gif(url, KeptGif::Bytes(&webm)),
        None if size <= KEPT_UNMADE => keep_gif(url, KeptGif::File(download)),
        None => None,
    }
}
