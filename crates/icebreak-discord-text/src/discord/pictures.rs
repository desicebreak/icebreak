use super::*;
use icebreak_media::decoders::{ICON_SIDE, decode_icon, decode_picture, decode_svg};
use icebreak_model::chat::{EFFECT_PICTURE, Picture, VIEW_AVATAR, VIEW_AVATAR_SIDE};

/// Encoded bytes held until a decoder takes its turn. Public pictures
/// above one cache chunk can be read in place. Small files stay cheaper
/// to read directly, and private pictures stay encrypted on disk.
pub(super) enum Encoded {
    Bytes(Vec<u8>),
    Mapped(memmap2::Mmap),
}

impl Encoded {
    pub(super) fn cached(url: &str) -> Option<Self> {
        use icebreak_discord_api::cache::{KeptReader, open_picture};
        use std::io::Read;

        let mut reader = open_picture(url, MAX_PICTURE_BYTES)?;
        let size = reader.length()? as usize;
        if size >= 64 * 1024
            && let KeptReader::Plain(file) = &reader
        {
            // SAFETY: the public picture cache publishes a new file
            // by rename. Neither replacement nor eviction edits this one.
            if let Ok(mapped) = unsafe { memmap2::Mmap::map(file) } {
                return Some(Self::Mapped(mapped));
            }
        }
        let mut data = Vec::with_capacity(size);
        reader.read_to_end(&mut data).ok()?;
        Some(Self::Bytes(data))
    }

    fn bytes(&self) -> &[u8] {
        match self {
            Self::Bytes(data) => data,
            Self::Mapped(data) => data,
        }
    }
}

/// A picture decoded from what was downloaded from `url`. When it's an
/// animation and Icebreak keeps the file on disk, its frames read from there
/// rather than from a copy in memory.
pub(crate) fn read_kept(url: &str, mut picture: Picture) -> Picture {
    if picture.animation.is_some()
        && let Some(file) = icebreak_discord_api::cache::kept_picture(url)
    {
        picture.read_from(std::sync::Arc::new(file));
    }
    picture
}

/// Downloads server icons and avatars, and reports each as [`MediaEvent::Picture`].
/// Dropping it cancels the downloads.
pub(crate) struct Pictures {
    /// Counts the batches asked for, which take turns newest first.
    pub(super) batches: u64,
    pub(super) loads: Arc<PictureLoads>,
    pub(super) prefetch: Arc<Prefetch>,
    prefetch_started: bool,
    pub(super) tasks: JoinSet<()>,
}

/// Foreground and background share jobs by URL, as well as all their limits.
pub(super) struct PictureLoads {
    pub(super) turns: Arc<Turns>,
    /// Both queues take the newest batch first, before reading any encoded
    /// bytes and before decoding them respectively.
    pub(super) buffers: Arc<Turns>,
    pub(super) decodes: Arc<Turns>,
    pub(super) backoff: Mutex<Backoff>,
    pub(super) pending: Arc<Mutex<HashMap<String, Waiting>>>,
    /// The pictures that failed for good, which aren't tried again: Discord
    /// said there is none, or what came doesn't decode. One that failed only
    /// while Discord or the network was down is tried again when asked for.
    pub(super) failed: Mutex<HashSet<String>>,
}

/// A picture on its way: the batch it goes in, what calls it off, and where
/// to show it. A prefetch promoted to the foreground gains an event sender
/// and a newer batch without starting a second download.
pub(super) struct Waiting {
    pub(super) batch: Arc<AtomicU64>,
    pub(super) cancel: AbortHandle,
    pub(super) events: Option<UnboundedSender<Event>>,
}

/// Only URLs are queued; a fixed number of workers owns the active jobs.
#[derive(Default)]
pub(super) struct Prefetch {
    pub(super) queue: Mutex<PrefetchQueue>,
    pub(super) ready: Notify,
}

#[derive(Default)]
pub(super) struct PrefetchQueue {
    pub(super) urls: VecDeque<Arc<str>>,
    pub(super) queued: HashSet<Arc<str>>,
}

impl Pictures {
    pub(crate) fn new() -> Self {
        Self {
            batches: 0,
            loads: PictureLoads::new(),
            prefetch: Arc::default(),
            prefetch_started: false,
            tasks: JoinSet::new(),
        }
    }

    /// Fills the disk cache using a fixed worker pool and a deduplicated URL
    /// queue, without decoding or retaining pictures. Its batch goes behind
    /// everything shown. A foreground request promotes the same active job
    /// rather than downloading that URL twice.
    pub(crate) fn prefetch(&mut self, discord: &Discord, urls: Vec<String>) {
        while self.tasks.try_join_next().is_some() {}
        self.prefetch.enqueue(&self.loads, urls);
        self.start_prefetch(discord);
    }

    /// Nearby rows precede the bulk queue, but never a foreground load.
    pub(crate) fn nearby(&mut self, discord: &Discord, urls: Vec<String>) {
        self.prefetch.queue_urls(&self.loads, urls, true);
        self.start_prefetch(discord);
    }

    /// Cancellation can leave a foreground emoji to warm in the background
    /// even before an explicit prefetch call arrives.
    fn start_prefetch(&mut self, discord: &Discord) {
        if !self.prefetch_started {
            self.prefetch_started = true;
            for _ in 0..PREFETCH_WORKERS {
                let (discord, loads, prefetch) =
                    (discord.clone(), self.loads.clone(), self.prefetch.clone());
                self.tasks.spawn(async move {
                    prefetch.run(&discord, &loads).await;
                });
            }
        }
    }

    /// Shows `urls`: those kept on disk at once, the rest as they download,
    /// a few at a time, the newest batch asked for first, each in the order
    /// given. One already on its way moves into this batch rather than going
    /// twice, so what a picker shows now goes ahead of what it asked for as it
    /// scrolled past. A picture whose download may work later is tried again,
    /// after a wait every download keeps to; one that fails for good is logged
    /// and left out, and its initial shows instead.
    pub(crate) fn fetch(
        &mut self,
        discord: &Discord,
        urls: Vec<String>,
        events: &UnboundedSender<Event>,
    ) {
        while self.tasks.try_join_next().is_some() {}
        self.batches += 1;
        for url in urls {
            if url.contains("/emojis/") {
                self.start_prefetch(discord);
            }
            let Some((pending, registration)) =
                self.loads.register(url, self.batches, Some(events.clone()))
            else {
                continue;
            };
            let (discord, loads) = (discord.clone(), self.loads.clone());
            // The registration is captured before the task's first poll, so
            // even an immediate abort removes it from the pending map.
            self.tasks.spawn(async move {
                let _ = Abortable::new(loads.fetch(&discord, pending), registration).await;
            });
        }
    }

    /// Calls off foreground jobs for `urls`, including promoted prefetches.
    /// Emoji still warm the disk cache through the bounded background queue;
    /// an already cache-only job stays there, even on duplicate cancellation.
    /// A blocking decode finishes with its slots held but its result discarded.
    pub(crate) fn cancel(&mut self, urls: &[String]) {
        // A finished job keeps its place in the set until one is reaped, and
        // the next fetch may be long after a close: reap here, so what the
        // picker's burst ran keeps nothing once it has.
        while self.tasks.try_join_next().is_some() {}
        for url in urls {
            let waiting = {
                let mut pending = locked(&self.loads.pending);
                if pending
                    .get(url)
                    .is_some_and(|waiting| waiting.events.is_some())
                {
                    pending.remove(url)
                } else {
                    None
                }
            };
            if let Some(waiting) = waiting {
                waiting.cancel.abort();
                if url.contains("/emojis/") {
                    // Release pending before enqueue: the queue takes its lock
                    // first. The old Pending can only remove its own identity,
                    // not a worker or foreground replacement for the same URL.
                    self.prefetch.enqueue(&self.loads, vec![url.clone()]);
                }
            }
        }
    }
}

impl PictureLoads {
    pub(super) fn new() -> Arc<Self> {
        Arc::new(Self {
            turns: Turns::new(PARALLEL_DOWNLOADS),
            buffers: Turns::new(PARALLEL_BUFFERS),
            decodes: Turns::new(PARALLEL_DECODES),
            backoff: Mutex::default(),
            pending: Arc::default(),
            failed: Mutex::default(),
        })
    }

    /// Registers a single job or promotes the one already doing this URL.
    /// Its guard is made before spawning, not inside the spawned future.
    pub(super) fn register(
        &self,
        url: String,
        batch: u64,
        events: Option<UnboundedSender<Event>>,
    ) -> Option<(Pending, AbortRegistration)> {
        let mut pending = locked(&self.pending);
        if let Some(waiting) = pending.get_mut(&url) {
            if events.is_some() {
                waiting.batch.store(batch, Ordering::Relaxed);
                waiting.events = events;
            }
            return None;
        }
        if locked(&self.failed).contains(&url) {
            if let Some(events) = events {
                let _ = events.send(Event::Media(MediaEvent::NoPicture(url)));
            }
            return None;
        }
        let batch = Arc::new(AtomicU64::new(batch));
        let (cancel, registration) = AbortHandle::new_pair();
        pending.insert(
            url.clone(),
            Waiting {
                batch: batch.clone(),
                cancel,
                events,
            },
        );
        Some((
            Pending {
                url,
                batch,
                pending: self.pending.clone(),
            },
            registration,
        ))
    }

    async fn fetch(&self, discord: &Discord, pending: Pending) {
        // Bound encoded data before reading the disk cache, and before
        // decoding what came, so the disk isn't read far ahead of the four
        // decoders. A picture the disk doesn't hold lets its turn go while it
        // downloads, which has turns of its own: downloads waiting out a
        // backoff held every turn, and kept the pictures the disk has from
        // showing until the network came back.
        let Some(reading) = self.buffers.take(&pending.batch).await else {
            return;
        };
        let url = pending.url.clone();
        let background = pending.batch.load(Ordering::Relaxed) == 0;
        let cached = tokio::task::spawn_blocking(move || {
            // A disk-only warmup needs neither a read nor a decode on a hit.
            if background && icebreak_discord_api::cache::picture_is_kept(&url) {
                return None;
            }
            Some(if background {
                None
            } else {
                Encoded::cached(&url)
            })
        })
        .await
        .ok()
        .flatten();
        let cached = match cached {
            Some(data) => data,
            None if pending.events().is_none() => return,
            // A foreground request promoted this warmup during the stat.
            None => {
                let url = pending.url.clone();
                tokio::task::spawn_blocking(move || Encoded::cached(&url))
                    .await
                    .ok()
                    .flatten()
            }
        };
        let (data, buffer) = match cached {
            Some(kept) => {
                tracing::trace!(url = %pending.url, bytes = kept.bytes().len(), "read a Discord picture from cache");
                (kept, Some(reading))
            }
            None => {
                drop(reading);
                match download(
                    discord,
                    &pending.url,
                    &self.turns,
                    &pending.batch,
                    &self.backoff,
                )
                .await
                {
                    Ok(data) => (Encoded::Bytes(data), None),
                    Err(for_good) => {
                        // Cache-only failures must not blacklist a picture
                        // before the foreground has ever tried to show it.
                        if for_good && let Some(events) = pending.events() {
                            locked(&self.failed).insert(pending.url.clone());
                            let _ = events
                                .send(Event::Media(MediaEvent::NoPicture(pending.url.clone())));
                        }
                        return;
                    }
                }
            }
        };
        if pending.events().is_none() {
            tracing::debug!(url = %pending.url, bytes = data.bytes().len(), "prefetched a picture");
            return;
        }
        let buffer = match buffer {
            Some(buffer) => buffer,
            None => match self.buffers.take(&pending.batch).await {
                Some(buffer) => buffer,
                None => return,
            },
        };
        let (width, height) = if pending.url.ends_with(VIEW_AVATAR) {
            (VIEW_AVATAR_SIDE, VIEW_AVATAR_SIDE)
        } else if pending.url.contains("/banners/") {
            BANNER_SIZE
        } else if pending.url.ends_with(EFFECT_PICTURE) {
            EFFECT_SIZE
        } else if is_frame_layer(&pending.url) {
            FRAME_SIZE
        } else if pending.url.contains("/collectibles-shop/") {
            COLLECTIBLE_SIZE
        } else if pending.url.contains("/badge-icons/") {
            (BADGE_SIZE, BADGE_SIZE)
        } else {
            (ICON_SIDE, ICON_SIDE)
        };
        let Some(decoding) = self.decodes.take(&pending.batch).await else {
            return;
        };
        let address = pending.url.clone();
        let decoded = tokio::task::spawn_blocking(move || {
            // Blocking work cannot be stopped by aborting the async task.
            // Keep both bounds in force until that work actually finishes.
            let (_buffer, _decoding) = (buffer, decoding);
            let picture = if icebreak_discord_proto::ready::is_asset_svg(&address) {
                decode_svg(data.bytes(), width, height)
            } else if (width, height) == (ICON_SIDE, ICON_SIDE)
                && let Encoded::Bytes(bytes) = data
            {
                decode_icon(bytes)
            } else {
                decode_picture(data.bytes(), width, height)
            };
            picture.map(|picture| read_kept(&address, picture))
        })
        .await;
        match decoded {
            Ok(Some(picture)) => pending.show(picture),
            _ => {
                tracing::debug!(url = %pending.url, "could not decode a Discord picture");
                locked(&self.failed).insert(pending.url.clone());
                if let Some(events) = pending.events() {
                    let _ = events.send(Event::Media(MediaEvent::NoPicture(pending.url.clone())));
                }
            }
        }
    }
}

impl Prefetch {
    pub(super) fn enqueue(&self, loads: &PictureLoads, urls: Vec<String>) {
        self.queue_urls(loads, urls, false);
    }

    fn queue_urls(&self, loads: &PictureLoads, mut urls: Vec<String>, nearby: bool) {
        if nearby {
            urls.reverse();
        }
        {
            // Queue before pending is the only nested lock order here and
            // in `next`; foreground jobs never need the queue lock.
            let mut queue = locked(&self.queue);
            let pending = locked(&loads.pending);
            let failed = locked(&loads.failed);
            for url in urls {
                if !pending.contains_key(&url) && !failed.contains(&url) {
                    // The queue and its membership set share the URL bytes.
                    let url: Arc<str> = url.into();
                    if queue.queued.insert(url.clone()) {
                        if nearby {
                            queue.urls.push_front(url);
                        } else {
                            queue.urls.push_back(url);
                        }
                    }
                }
            }
        }
        self.ready.notify_waiters();
    }

    pub(super) fn next(&self, loads: &PictureLoads) -> Option<(Pending, AbortRegistration)> {
        let mut queue = locked(&self.queue);
        while let Some(url) = queue.urls.pop_front() {
            queue.queued.remove(&url);
            // Register while still holding the queue lock: overlapping
            // prefetch calls cannot slip this URL between the two maps.
            if let Some(job) = loads.register(url.to_string(), 0, None) {
                return Some(job);
            }
        }
        None
    }

    pub(super) async fn run(&self, discord: &Discord, loads: &PictureLoads) {
        loop {
            if icebreak_discord_api::media_policy::current().pictures == 0 {
                icebreak_discord_api::media_policy::unmetered().await;
            }
            let ready = self.ready.notified();
            tokio::pin!(ready);
            // Register the wake before checking the queue, so an enqueue
            // between that check and the await cannot strand work.
            ready.as_mut().enable();
            if let Some((pending, registration)) = self.next(loads) {
                let _ = Abortable::new(loads.fetch(discord, pending), registration).await;
            } else {
                ready.await;
            }
        }
    }
}

/// A picture on its way, which [`PictureLoads::pending`] lists until it ends.
pub(super) struct Pending {
    pub(super) url: String,
    /// Its own batch, so it ends its own wait rather than a later one for
    /// the same picture, asked for after this one was called off.
    pub(super) batch: Arc<AtomicU64>,
    pub(super) pending: Arc<Mutex<HashMap<String, Waiting>>>,
}

impl Pending {
    /// Finishes a cache-only job atomically with checking for promotion.
    /// A foreground request arriving afterwards creates a new cache read;
    /// one arriving before this check uses the bytes already in hand.
    pub(super) fn events(&self) -> Option<UnboundedSender<Event>> {
        let mut pending = locked(&self.pending);
        let waiting = pending.get(&self.url)?;
        if !Arc::ptr_eq(&waiting.batch, &self.batch) {
            return None;
        }
        let events = waiting.events.clone();
        if events.is_none() {
            pending.remove(&self.url);
        }
        events
    }

    /// Cancellation and replacement may happen while a blocking decode runs.
    /// Keep the identity check and send under the same lock as cancellation.
    pub(super) fn show(&self, picture: Picture) {
        let pending = locked(&self.pending);
        if let Some(waiting) = pending.get(&self.url)
            && Arc::ptr_eq(&waiting.batch, &self.batch)
            && let Some(events) = &waiting.events
        {
            let _ = events.send(Event::Media(MediaEvent::Picture {
                url: self.url.clone(),
                picture: Arc::new(picture),
            }));
        }
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        let mut pending = locked(&self.pending);
        if pending
            .get(&self.url)
            .is_some_and(|waiting| Arc::ptr_eq(&waiting.batch, &self.batch))
        {
            pending.remove(&self.url);
        }
    }
}

/// Waits out the shared backoff without holding a network turn. A request
/// may have queued before another download failed, so it must check again
/// after getting its turn, not just before joining the queue.
pub(super) async fn download_turn(
    turns: &Arc<Turns>,
    batch: &Arc<AtomicU64>,
    backoff: &Mutex<Backoff>,
) -> Option<Turn> {
    loop {
        let until = locked(backoff).until(Instant::now());
        if let Some(until) = until {
            tokio::time::sleep_until(until.into()).await;
            continue;
        }
        let turn = turns.take(batch).await?;
        let until = locked(backoff).until(Instant::now());
        if let Some(until) = until {
            drop(turn);
            tokio::time::sleep_until(until.into()).await;
        } else {
            return Some(turn);
        }
    }
}

/// Downloads a picture in its turn, trying again after the wait every
/// download keeps to while it may work later. The turn is held only while
/// downloading. A failure says whether it was for good, as an answer that
/// there is no such picture is, rather than one that may work later or a
/// download called off.
pub(super) async fn download(
    discord: &Discord,
    url: &str,
    turns: &Arc<Turns>,
    batch: &Arc<AtomicU64>,
    backoff: &Mutex<Backoff>,
) -> Result<Vec<u8>, bool> {
    let mut tries = 0;
    loop {
        let turn = download_turn(turns, batch, backoff).await.ok_or(false)?;
        if batch.load(Ordering::Relaxed) == 0
            && icebreak_discord_api::media_policy::current().pictures == 0
        {
            return Err(false);
        }
        tries += 1;
        let started = Instant::now();
        let result = discord.download_now(url, MAX_PICTURE_BYTES).await;
        match result {
            Ok(data) => {
                locked(backoff).succeeded();
                return Ok(data);
            }
            Err(error) => {
                let retryable = icebreak_discord_api::api::may_work_later(&error);
                if retryable {
                    // Publish the wait before handing the turn to a queued
                    // request, including when this URL used its last try.
                    locked(backoff).failed(started, Instant::now());
                }
                if retryable && tries < PICTURE_TRIES {
                    tracing::debug!(%error, %url, tries, "will download a Discord picture again");
                } else {
                    tracing::debug!(%error, %url, "could not download a Discord picture");
                    return Err(!retryable);
                }
            }
        }
        drop(turn);
    }
}
