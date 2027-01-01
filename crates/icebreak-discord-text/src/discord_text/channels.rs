//! The open channel and those open lately, and who is typing in them.

use super::*;
use super::{guesses::GUESSES, in_view::IN_VIEW};
use std::sync::Mutex;

struct PreviewEntry {
    key: String,
    picture: Arc<Picture>,
    prev: Option<usize>,
    next: Option<usize>,
}

/// Decoded previews shared by all recent channels. Active rows hold their
/// own handles; closing a channel leaves only this bounded cache owning pixels.
#[derive(Default)]
pub(super) struct PreviewCache {
    index: HashMap<String, usize>,
    entries: Vec<Option<PreviewEntry>>,
    free: Vec<usize>,
    /// Least recently used.
    head: Option<usize>,
    /// Most recently used.
    tail: Option<usize>,
    bytes: usize,
    last_use: Option<Instant>,
}

/// Recent DMs and unread server channels loaded as Discord connects, so the
/// ones likeliest to be opened open at once. A phone leaves the channels to
/// the list in view (`in_view.rs`): it would follow whole servers for them.
const PREFETCHED_DMS: usize = if icebreak_discord_api::media_policy::PHONE {
    5
} else {
    15
};
const PREFETCHED_UNREAD: usize = if icebreak_discord_api::media_policy::PHONE {
    0
} else {
    6
};
/// What the previews kept may take on a display with a pixel to each point.
pub(super) const PREVIEW_CACHE_BYTES: usize = if icebreak_discord_api::media_policy::PHONE {
    8 * 1024 * 1024
} else {
    32 * 1024 * 1024
};
// A quick reverse scroll gets the whole cache. After two minutes with no
// preview traffic keep the most recent spare pictures as well as everything
// still in use.
const PREVIEW_IDLE: Duration = Duration::from_secs(120);
const IDLE_SPARES: usize = if icebreak_discord_api::media_policy::PHONE {
    2 * 1024 * 1024
} else {
    4 * 1024 * 1024
};
pub(super) type SharedPreviews = Arc<Mutex<PreviewCache>>;

impl PreviewCache {
    fn unlink(&mut self, idx: usize) {
        let (prev, next) = {
            let entry = self.entries[idx].as_mut().expect("linked entry exists");
            (entry.prev.take(), entry.next.take())
        };
        match prev {
            Some(prev) => self.entries[prev].as_mut().expect("prev exists").next = next,
            None => self.head = next,
        }
        match next {
            Some(next) => self.entries[next].as_mut().expect("next exists").prev = prev,
            None => self.tail = prev,
        }
    }

    fn push_back(&mut self, idx: usize) {
        let prev = self.tail;
        {
            let entry = self.entries[idx].as_mut().expect("pushed entry exists");
            entry.prev = prev;
            entry.next = None;
        }
        match prev {
            Some(prev) => self.entries[prev].as_mut().expect("tail exists").next = Some(idx),
            None => self.head = Some(idx),
        }
        self.tail = Some(idx);
    }

    fn remove_slot(&mut self, idx: usize) {
        self.unlink(idx);
        if let Some(entry) = self.entries[idx].take() {
            self.index.remove(&entry.key);
            self.bytes -= entry.picture.rgba.len();
            self.free.push(idx);
        }
    }

    pub(super) fn get(&mut self, url: &str) -> Option<Arc<Picture>> {
        let &idx = self.index.get(url)?;
        self.unlink(idx);
        self.push_back(idx);
        self.last_use = Some(Instant::now());
        Some(self.entries[idx].as_ref()?.picture.clone())
    }

    pub(super) fn insert(&mut self, url: String, picture: Arc<Picture>) {
        if let Some(&idx) = self.index.get(&url) {
            self.remove_slot(idx);
        }
        let bytes = picture.rgba.len();
        // A dense display's previews are larger, and as many are kept.
        let density = icebreak_model::density::get();
        let most = (PREVIEW_CACHE_BYTES as f64 * density) as usize;
        if bytes > most {
            return;
        }
        while self.bytes + bytes > most {
            let Some(oldest) = self.head else {
                break;
            };
            self.remove_slot(oldest);
        }
        let entry = PreviewEntry {
            key: url.clone(),
            picture,
            prev: None,
            next: None,
        };
        let idx = if let Some(idx) = self.free.pop() {
            self.entries[idx] = Some(entry);
            idx
        } else {
            let idx = self.entries.len();
            self.entries.push(Some(entry));
            idx
        };
        self.index.insert(url, idx);
        self.push_back(idx);
        self.bytes += bytes;
        self.last_use = Some(Instant::now());
    }

    fn trim_idle<'a>(&mut self, now: Instant, displayed: impl Iterator<Item = &'a Arc<Picture>>) {
        if self.bytes <= IDLE_SPARES
            || !self
                .last_use
                .is_some_and(|last| now.duration_since(last) >= PREVIEW_IDLE)
        {
            return;
        }
        self.last_use = None;
        // A renderer handle owns the picture too, even after its row
        // leaves the viewport. It goes on the next sync once we let go.
        // Look at the actual rows, only once when the cache goes idle.
        let active: HashSet<_> = displayed.map(Arc::as_ptr).collect();
        let mut spare = 0;
        let mut drop_slots = Vec::new();
        let mut over = false;
        let mut cursor = self.tail;
        while let Some(idx) = cursor {
            let entry = self.entries[idx].as_ref().expect("linked entry exists");
            cursor = entry.prev;
            if active.contains(&Arc::as_ptr(&entry.picture)) {
                continue;
            }
            if !over {
                spare += entry.picture.rgba.len();
                if spare > IDLE_SPARES {
                    over = true;
                    drop_slots.push(idx);
                }
            } else {
                drop_slots.push(idx);
            }
        }
        for idx in drop_slots {
            self.remove_slot(idx);
        }
    }
}

/// The open channel and those open lately, kept so going back to one shows
/// it at once. Closed channels follow live events too, and the latest page
/// loads again when one opens, for what they missed.
#[derive(Default)]
pub struct Channels {
    /// What the pointer has loading ahead of a click.
    pub(super) guesses: guesses::Guesses,
    /// What the sidebar shows, whose likeliest load too.
    pub(super) in_view: in_view::InView,
    pub(super) open: Option<OpenChannel>,
    /// A thread shown beside the open channel, kept as live as it.
    pub(super) aside: Option<OpenChannel>,
    /// Most recently visited last.
    pub(super) recent: Vec<OpenChannel>,
    pub(super) previews: SharedPreviews,
    /// Who is typing in each channel, by user id, with their name and until when.
    pub(super) typing: HashMap<String, HashMap<String, (String, Instant)>>,
    /// Earliest scheduled check. An extension can leave it earlier than the
    /// next expiry, so a wake checks current deadlines before publishing.
    pub(super) typing_deadline: Option<Instant>,
    /// Where this account last told Discord it's typing, and when.
    pub(super) typed: Option<(String, Instant)>,
    /// Counts member searches, so one typed over before it went is dropped.
    pub(super) searches: Arc<std::sync::atomic::AtomicU64>,
}

/// How long a member search waits for more typing before it goes to Discord.
pub(super) const SEARCH_PAUSE: Duration = Duration::from_millis(300);

fn publish_typing(room: &str, mut names: Vec<String>, events: &UnboundedSender<Event>) {
    names.sort();
    let _ = events.send(Event::Room(RoomEvent::Typing {
        room: room.to_owned(),
        names,
    }));
}

impl Channels {
    pub(super) fn release_previews(&self) {
        let cached = std::mem::take(&mut *self.previews.lock().unwrap_or_else(|p| p.into_inner()));
        // What a row still shows stays with the row; the rest is freed here.
        let spare = cached
            .entries
            .iter()
            .flatten()
            .filter(|entry| Arc::strong_count(&entry.picture) == 1)
            .map(|entry| entry.picture.rgba.len() as u64);
        icebreak_memory::gave(icebreak_memory::Given {
            preview_bytes: spare.sum(),
            ..Default::default()
        });
    }

    pub(super) fn started_typing(
        &mut self,
        room: &str,
        user: &str,
        name: &str,
        until: Instant,
        events: &UnboundedSender<Event>,
    ) {
        self.typing
            .entry(room.to_owned())
            .or_default()
            .insert(user.to_owned(), (name.to_owned(), until));
        self.typing_deadline = Some(self.typing_deadline.map_or(until, |next| next.min(until)));
        self.typing_changed(room, events);
    }

    /// Forgets who stopped typing in `room`, and says who still is.
    pub(super) fn typing_changed(&mut self, room: &str, events: &UnboundedSender<Event>) {
        let now = Instant::now();
        let mut names = Vec::new();
        if let Some(typing) = self.typing.get_mut(room) {
            typing.retain(|_, (_, until)| *until > now);
            names = typing.values().map(|(name, _)| name.clone()).collect();
            if typing.is_empty() {
                self.typing.remove(room);
            }
        }
        if self.typing.is_empty() {
            self.typing_deadline = None;
        }
        publish_typing(room, names, events);
    }

    pub(super) fn expire_typing(&mut self, now: Instant, events: &UnboundedSender<Event>) {
        self.typing.retain(|room, typing| {
            let previous = typing.len();
            typing.retain(|_, (_, until)| *until > now);
            if typing.len() != previous {
                publish_typing(
                    room,
                    typing.values().map(|(name, _)| name.clone()).collect(),
                    events,
                );
            }
            !typing.is_empty()
        });
        self.typing_deadline = self
            .typing
            .values()
            .flat_map(|typing| typing.values().map(|(_, until)| *until))
            .min();
    }

    pub(super) fn close(&mut self) {
        let channel = self.open.take();
        self.keep(channel);
    }

    /// Stops showing the thread beside the open channel.
    pub(super) fn close_aside(&mut self) {
        let channel = self.aside.take();
        self.keep(channel);
    }

    /// Keeps a channel among the recent ones: up to [`KEPT_CHANNELS`]
    /// visited, and [`GUESSES`] and [`IN_VIEW`] more in all, where those
    /// loaded ahead and never opened go first.
    pub(super) fn keep(&mut self, channel: Option<OpenChannel>) {
        if let Some(mut channel) = channel {
            channel.shelve();
            if let Some(index) = self
                .recent
                .iter()
                .position(|kept| kept.room == channel.room)
            {
                self.recent.remove(index);
            }
            self.recent.push(channel);
            let visited = self.recent.iter().filter(|kept| !kept.prefetched);
            let ahead = if visited.count() > KEPT_CHANNELS {
                Some(false)
            } else {
                (self.recent.len() > KEPT_CHANNELS + GUESSES + IN_VIEW).then_some(true)
            };
            if let Some(ahead) = ahead
                && let Some(evict) = self.recent.iter().position(|kept| kept.prefetched == ahead)
            {
                self.recent.remove(evict);
            }
        }
    }

    /// Applies a live event to the closed channels. Each keeps only its
    /// newest messages, as on closing; a busy one would otherwise grow for
    /// the whole session.
    pub(super) fn follow(&mut self, event: &Live) {
        for kept in &mut self.recent {
            if kept.live(event) {
                kept.trim();
            }
        }
    }

    /// Live events went by without them, so every channel loads its latest
    /// page again when it next opens.
    pub(super) fn missed(&mut self) {
        for channel in self
            .open
            .iter_mut()
            .chain(&mut self.aside)
            .chain(&mut self.recent)
        {
            channel.missed();
        }
    }

    pub(super) fn trim_previews(&self) {
        let displayed = self
            .open
            .iter()
            .chain(&self.aside)
            .flat_map(|channel| channel.rendered.values())
            .flat_map(|row| &row.attachments)
            .filter_map(|attachment| attachment.preview.as_ref());
        self.previews
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .trim_idle(Instant::now(), displayed);
    }

    /// Warm recent conversations without selecting them or acknowledging reads.
    pub(super) fn prefetch(
        &mut self,
        snapshot: &Snapshot,
        discord: &Discord,
        done: &UnboundedSender<Done>,
    ) {
        // What was in view missed events while it was gone.
        self.in_view.again();
        if icebreak_discord_api::media_policy::hidden() {
            self.in_view.held = true;
            return;
        }
        use icebreak_discord_proto::ready::{Access, permission};
        let me = snapshot.user_id.as_deref().unwrap_or_default();
        let unread = snapshot.servers.iter().flat_map(|server| {
            server.text_channels().filter_map(move |channel| {
                let marks = channel.marks;
                if !marks.unread
                    || marks.muted
                    || marks.access == Access::Hidden
                    || channel.forum.is_some()
                    || server.channel_permissions(channel.channel, me, &server.marks.roles)
                        & permission::READ_MESSAGE_HISTORY
                        == 0
                {
                    return None;
                }
                Some(discord::room_id(&server.id, &channel.id))
            })
        });
        let recent = snapshot
            .conversations
            .iter()
            .filter(|dm| !dm.request && !dm.spam)
            .take(PREFETCHED_DMS)
            .map(|dm| discord::room_id(discord::DM_GUILD, &dm.id));
        for room in recent.chain(unread.take(PREFETCHED_UNREAD)) {
            if self.recent.len() < KEPT_CHANNELS || self.get_mut(&room).is_some() {
                self.warm(&room, None, discord, done);
            }
        }
    }

    /// Loads a channel's newest page ahead of its opening, unless it's in
    /// memory. One held that missed events while offline loads again.
    /// It never takes the place of a channel visited.
    pub(super) fn warm(
        &mut self,
        room: &str,
        read: Option<u64>,
        discord: &Discord,
        done: &UnboundedSender<Done>,
    ) {
        if let Some(channel) = self.get_mut(room) {
            channel.load_ahead(discord, done, read);
        } else if let Some(mut channel) = OpenChannel::new(room) {
            channel.previews = self.previews.clone();
            channel.prefetched = true;
            self.keep(Some(channel));
            if let Some(channel) = self.recent.last_mut() {
                channel.load_ahead(discord, done, read);
            }
        }
    }

    pub(super) fn reopen(&mut self, room: &str) -> Option<OpenChannel> {
        let index = self
            .recent
            .iter()
            .position(|channel| channel.room == room)?;
        let mut channel = self.recent.remove(index);
        channel.prefetched = false;
        // Keep stale messages visible while the caller refreshes latest history.
        Some(channel)
    }

    pub(super) fn get_mut(&mut self, room: &str) -> Option<&mut OpenChannel> {
        self.open
            .iter_mut()
            .chain(&mut self.aside)
            .chain(&mut self.recent)
            .find(|channel| channel.room == room)
    }

    /// The open channel, or the thread beside it, if it's `room`.
    pub(super) fn shown_mut(&mut self, room: &str) -> Option<&mut OpenChannel> {
        self.open
            .iter_mut()
            .chain(&mut self.aside)
            .find(|channel| channel.room == room)
    }

    /// Whether `room` is on screen: the open channel or the thread beside it.
    pub(super) fn is_open(&self, room: &str) -> bool {
        self.open
            .iter()
            .chain(&self.aside)
            .any(|channel| channel.room == room)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(bytes: usize) -> Arc<Picture> {
        Arc::new(Picture {
            rgba: icebreak_model::chat::Pixels::new(0, 0, vec![0; bytes]),
            ..Default::default()
        })
    }

    #[test]
    fn dropping_the_cache_keeps_only_the_rows_own_previews() {
        let channels = Channels::default();
        let visible = picture(12);
        let cached = picture(24);
        let weak = Arc::downgrade(&cached);
        let mut cache = channels.previews.lock().unwrap();
        cache.insert("visible".into(), visible.clone());
        cache.insert("cached".into(), cached);
        drop(cache);
        channels.release_previews();
        assert_eq!(channels.previews.lock().unwrap().bytes, 0);
        assert!(weak.upgrade().is_none());
        assert_eq!(Arc::strong_count(&visible), 1);
    }

    #[test]
    fn idle_previews_keep_active_rows_and_the_most_recent_spares() {
        let mut cache = PreviewCache::default();
        let visible = picture(IDLE_SPARES);
        cache.insert("visible".into(), visible.clone());
        for key in ["revisited", "cold", "recent"] {
            cache.insert(key.into(), picture(IDLE_SPARES / 2));
        }
        let handle = cache.get("cold").unwrap();
        drop(cache.get("recent").unwrap());
        let first = cache.last_use.unwrap();
        cache.trim_idle(
            first + PREVIEW_IDLE - Duration::from_secs(1),
            std::iter::once(&visible),
        );
        assert_eq!(cache.index.len(), 4);
        drop(cache.get("revisited").unwrap());
        cache.trim_idle(
            cache.last_use.unwrap() + PREVIEW_IDLE,
            std::iter::once(&visible),
        );
        assert!(cache.get("cold").is_none());
        assert_eq!(Arc::strong_count(&handle), 1);
        assert_eq!(cache.bytes, 2 * IDLE_SPARES);
        assert!(cache.get("recent").is_some());
        assert!(cache.get("revisited").is_some());
        assert!(Arc::ptr_eq(&cache.get("visible").unwrap(), &visible));
    }

    #[test]
    fn previews_evict_by_bytes_and_recent_use_without_invalidating_visible_handles() {
        let mut cache = PreviewCache::default();
        let first = picture(PREVIEW_CACHE_BYTES / 2);
        let weak = Arc::downgrade(&first);
        cache.insert("first".into(), first.clone());
        cache.insert("second".into(), picture(PREVIEW_CACHE_BYTES / 2));
        assert!(Arc::ptr_eq(&first, &cache.get("first").unwrap()));
        cache.insert("third".into(), picture(PREVIEW_CACHE_BYTES / 2));
        assert!(
            cache.get("second").is_none(),
            "least recently used leaves first"
        );
        cache.insert("fourth".into(), picture(PREVIEW_CACHE_BYTES / 2));
        assert!(cache.get("first").is_none());
        assert!(
            weak.upgrade().is_some(),
            "a visible row still owns its handle"
        );
        drop(first);
        assert!(
            weak.upgrade().is_none(),
            "eviction releases the cache's ownership"
        );
        assert_eq!(cache.bytes, PREVIEW_CACHE_BYTES);
        cache.insert("third".into(), picture(64));
        assert_eq!(cache.bytes, PREVIEW_CACHE_BYTES / 2 + 64);
        cache.insert("oversized".into(), picture(PREVIEW_CACHE_BYTES + 1));
        assert!(cache.get("oversized").is_none());
        assert_eq!(cache.bytes, PREVIEW_CACHE_BYTES / 2 + 64);
    }
}
