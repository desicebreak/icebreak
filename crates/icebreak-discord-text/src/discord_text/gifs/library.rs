//! Every favourite GIF kept ready: on disk, and its first frame decoded for the
//! picker to hold, so that it opens on pictures however far it scrolls.

use super::{ahead::is_own_thumbnail, *};
use futures_util::StreamExt;
use icebreak_discord_api::{
    cache::{self, KeptGif},
    service::{Asked, SIGNED_AT_ONCE},
};
use icebreak_model::chat::GIF_TILE;
use std::{
    collections::{HashMap, HashSet},
    sync::Mutex,
    time::Duration,
};

/// Favourites decoded at once, of the turns no tile asks for.
const DECODES: usize = 3;
/// How long to wait once a host has had enough, and how often.
const RATE_LIMIT_WAIT: Duration = Duration::from_secs(60);
const RATE_LIMIT_WAITS: u32 = 10;
/// How long to wait before the one other try at a download that failed.
const FAILED_WAIT: Duration = Duration::from_secs(15);

/// A download up to this size is kept as it came, rather than starting an
/// encoder for it.
const ORIGINAL_LIMIT: u64 = 1024 * 1024;

/// What fetching one favourite ahead came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ahead {
    AlreadyKept,
    /// Found gone in the last week, or refused in the last day.
    Skipped,
    /// Kept, from a download of this many bytes.
    Fetched(u64),
    Gone,
    RateLimited,
    /// The host answers with an error.
    Refused,
    Failed,
}

/// What a start's fetching ahead came to, which the log reports.
#[derive(Default)]
pub(super) struct FetchedAhead {
    pub(super) already_kept: usize,
    pub(super) skipped: usize,
    pub(super) fetched: usize,
    pub(super) bytes: u64,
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
            Ahead::Gone => self.gone += 1,
            Ahead::RateLimited => self.rate_limited += 1,
            Ahead::Refused | Ahead::Failed => self.failed += 1,
        }
    }
}

/// The favourites being kept: what each step works with.
struct Library {
    discord: Discord,
    events: UnboundedSender<Event>,
    /// Those to decode as well.
    decode: HashSet<String>,
    /// The addresses of attached files, signed again.
    signed: HashMap<String, String>,
    /// The attached files Discord was asked to sign and didn't.
    unsigned: HashSet<String>,
    fetched: Mutex<FetchedAhead>,
    /// Those that can't be had, which the picker leaves out.
    missing: Mutex<HashSet<String>>,
    asked: Asked,
}

/// Those of `urls` that couldn't be had when last asked for. They're left out
/// until one comes, also while they're asked for again.
pub(super) fn missing(urls: &[String]) -> Vec<String> {
    let missing = |url: &&String| cache::gif_was_missing(url) && !cache::has_gif(url);
    urls.iter().filter(missing).cloned().collect()
}

/// Keeps the favourites at `urls`, and no others, and decodes those in
/// `decode`: first those on disk, then the rest as they're fetched. A list
/// asked for later takes over: this one finishes the downloads it started,
/// which the later one then finds on disk.
pub(super) async fn keep_favorites(
    discord: Discord,
    urls: Vec<String>,
    decode: HashSet<String>,
    events: UnboundedSender<Event>,
    asked: Asked,
) {
    let favorites = urls.len();
    let Some(_turn) = asked.turn().await else {
        return;
    };
    let Ok((kept, missing, left_out, room)) = tokio::task::spawn_blocking(move || {
        // The favourites are exactly these, so the cache lets the others go.
        cache::retain_gif_thumbnails(&urls);
        let (kept, missing): (Vec<_>, Vec<_>) =
            urls.into_iter().partition(|url| cache::has_gif(url));
        let left_out = self::missing(&missing);
        (kept, missing, left_out, cache::gif_room())
    })
    .await
    else {
        return;
    };
    let mut library = Library {
        discord,
        events,
        decode,
        signed: HashMap::new(),
        unsigned: HashSet::new(),
        asked,
        missing: Mutex::new(left_out.into_iter().collect()),
        fetched: Mutex::new(FetchedAhead {
            already_kept: kept.len(),
            ..FetchedAhead::default()
        }),
    };
    library.tell_missing();
    let broken = library.show_kept(kept).await;
    if broken.is_empty() && missing.is_empty() {
        return;
    }
    let workers = tokio::select! {
        budget = media_policy::unmetered() => budget.gifs,
        () = library.over() => return,
    };
    let missing: Vec<String> = broken.into_iter().chain(missing).collect();
    library.sign(&missing).await;
    let library = &library;
    futures_util::stream::iter(missing)
        .for_each_concurrent(workers, |url| library.fetch(url, room))
        .await;
    let ahead = library.fetched();
    // Those skipped are skipped at each start.
    if ahead.fetched + ahead.gone + ahead.failed + ahead.rate_limited == 0 {
        return;
    }
    tracing::info!(
        favorites,
        already_kept = ahead.already_kept,
        skipped = ahead.skipped,
        fetched = ahead.fetched,
        megabytes = ahead.bytes / 1_000_000,
        gone = ahead.gone,
        failed = ahead.failed,
        rate_limited = ahead.rate_limited,
        "fetched favourite GIFs ahead"
    );
}

impl Library {
    /// Whether nobody wants more of this list: the app closed, or a later
    /// list takes over.
    fn is_over(&self) -> bool {
        self.events.is_closed() || self.asked.superseded()
    }

    /// Returns once [`Self::is_over`].
    async fn over(&self) {
        tokio::select! {
            () = self.events.closed() => {}
            () = self.asked.passed() => {}
        }
    }

    fn fetched(&self) -> std::sync::MutexGuard<'_, FetchedAhead> {
        self.fetched
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn missing(&self) -> std::sync::MutexGuard<'_, HashSet<String>> {
        self.missing
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn tell_missing(&self) {
        let missing = self.missing().iter().cloned().collect();
        let _ = self
            .events
            .send(Event::Expressions(ExpressionEvent::MissingFavoriteGifs(
                missing,
            )));
    }

    /// The favourite at `url` can be had, or can't.
    fn is_missing(&self, url: &str, missing: bool) {
        let changed = if missing {
            self.missing().insert(url.to_owned())
        } else {
            self.missing().remove(url)
        };
        if changed {
            self.tell_missing();
        }
    }

    /// Decodes those of `kept` that are wanted, and gives back the ones
    /// that don't show, to be fetched again.
    async fn show_kept(&self, kept: Vec<String>) -> Vec<String> {
        futures_util::stream::iter(kept)
            .map(|url| async move { (!self.show(&url).await).then_some(url) })
            .buffered(DECODES)
            .filter_map(std::future::ready)
            .collect()
            .await
    }

    /// Decodes the favourite kept of `url`, if it's wanted; false when it
    /// doesn't show, which lets go of its file.
    async fn show(&self, url: &str) -> bool {
        if !self.decode.contains(url) || self.is_over() {
            return true;
        }
        let address = url.to_owned();
        // After every tile that waits for its own.
        let Some(turn) = PICTURE_TURNS.take(&Arc::default()).await else {
            return true;
        };
        let picture = tokio::task::spawn_blocking(move || {
            let _turn = turn;
            let file = cache::kept_gif(&address)?;
            let picture = decode_held(&file, GIF_TILE.0, GIF_TILE.1);
            if picture.is_none() {
                cache::forget_gif(&address);
            }
            picture
        })
        .await
        .ok()
        .flatten();
        let shown = picture.is_some();
        if shown {
            let _ = self
                .events
                .send(Event::Expressions(ExpressionEvent::GifPicture {
                    url: url.to_owned(),
                    picture: picture.map(Arc::new),
                }));
        }
        shown
    }

    /// Signs the addresses of the attached files among `urls`, which Discord
    /// serves to nobody without.
    async fn sign(&mut self, urls: &[String]) {
        let attached: Vec<String> = urls
            .iter()
            .filter(|url| icebreak_discord_proto::gifs::attached(url))
            .cloned()
            .collect();
        for some in attached.chunks(SIGNED_AT_ONCE) {
            if self.is_over() {
                return;
            }
            match self.discord.refresh_attachments(some).await {
                Ok(fresh) => {
                    self.signed.extend(fresh);
                    let unsigned = some.iter().filter(|url| !self.signed.contains_key(*url));
                    self.unsigned.extend(unsigned.cloned());
                }
                Err(error) => {
                    tracing::debug!(%error, "could not sign favourite GIFs' addresses");
                }
            }
        }
    }

    /// Fetches the favourite at `url` and decodes it, waiting out a host that
    /// has had enough and trying once more after a failure.
    async fn fetch(&self, url: String, room: u64) {
        let (mut waits, mut failed) = (0, false);
        let ahead = loop {
            tokio::select! {
                biased;
                () = self.over() => return,
                _ = media_policy::unmetered() => {}
            }
            if self.fetched().bytes >= room {
                return;
            }
            let ahead = self.fetch_once(&url).await;
            let wait = match ahead {
                Ahead::RateLimited if waits < RATE_LIMIT_WAITS => {
                    waits += 1;
                    RATE_LIMIT_WAIT
                }
                Ahead::Refused | Ahead::Failed if !failed => {
                    failed = true;
                    FAILED_WAIT
                }
                _ => break ahead,
            };
            tokio::select! {
                _ = tokio::time::sleep(wait) => {}
                () = self.over() => return,
            }
        };
        if ahead == Ahead::Refused {
            let refused = url.clone();
            let _ = tokio::task::spawn_blocking(move || cache::gif_is_refused(&refused)).await;
        }
        self.fetched().count(ahead);
        match ahead {
            Ahead::Fetched(_) => {
                let shows = self.show(&url).await;
                if !shows {
                    cache::gif_is_gone(&url);
                }
                self.is_missing(&url, !shows);
            }
            Ahead::AlreadyKept => self.is_missing(&url, false),
            Ahead::Skipped | Ahead::Gone | Ahead::Refused => self.is_missing(&url, true),
            Ahead::RateLimited | Ahead::Failed => {}
        }
    }

    async fn fetch_once(&self, url: &str) -> Ahead {
        let known = url.to_owned();
        let found = tokio::task::spawn_blocking(move || {
            if cache::has_gif(&known) {
                Some(Ahead::AlreadyKept)
            } else {
                cache::gif_is_left_out(&known).then_some(Ahead::Skipped)
            }
        })
        .await;
        if let Ok(Some(found)) = found {
            return found;
        }
        let source = self.signed.get(url).map_or(url, String::as_str);
        match download_gif(&self.discord, source, KEPT_UNMADE, MAX_FAVORITE_BYTES).await {
            Ok(download) => keep(url.to_owned(), download).await,
            // Discord answers so for an attached file that isn't signed, too, as
            // when signing them failed.
            Err(NoDownload::Gone | NoDownload::Refused)
                if icebreak_discord_proto::gifs::attached(url)
                    && !self.signed.contains_key(url)
                    && !self.unsigned.contains(url) =>
            {
                Ahead::Failed
            }
            Err(NoDownload::TooLarge | NoDownload::Gone) => {
                cache::gif_is_gone(url);
                Ahead::Gone
            }
            Err(NoDownload::RateLimited) => Ahead::RateLimited,
            Err(NoDownload::Refused) => Ahead::Refused,
            Err(NoDownload::Failed) => Ahead::Failed,
        }
    }
}

/// Keeps `download` as the favourite's at `url`: as it came when it's small or
/// a video, or else a thumbnail made of it, one at a time and only with time
/// nothing else has a use for.
async fn keep(url: String, download: PathBuf) -> Ahead {
    static ENCODING: Semaphore = Semaphore::const_new(1);
    let Ok(size) = std::fs::metadata(&download).map(|file| file.len()) else {
        return Ahead::Failed;
    };
    let file = download.clone();
    let as_is = tokio::task::spawn_blocking(move || {
        size <= ORIGINAL_LIMIT || is_own_thumbnail(&file, size)
    })
    .await
    .unwrap_or(false);
    let turn = if as_is {
        None
    } else {
        ENCODING.acquire().await.ok()
    };
    tokio::task::spawn_blocking(move || {
        let _turn = turn;
        let ahead = if as_is {
            cache::keep_gif(&url, KeptGif::File(&download))
                .map_or(Ahead::Failed, |_| Ahead::Fetched(size))
        } else {
            let width = icebreak_discord_proto::gifs::KEPT_WIDTH;
            if icebreak_media::quietly(|| thumbnail(&url, &download, width)).is_some() {
                Ahead::Fetched(size)
            } else {
                cache::gif_is_gone(&url);
                Ahead::Gone
            }
        };
        let _ = std::fs::remove_file(&download);
        ahead
    })
    .await
    .unwrap_or(Ahead::Failed)
}
