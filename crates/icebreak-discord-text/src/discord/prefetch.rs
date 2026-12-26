//! The background queue that fills the disk cache, and decodes what the
//! pickers hold ahead of being opened.

use super::pictures::*;
use super::*;
use std::collections::hash_map::Entry;

/// Only URLs are queued; a fixed number of workers owns the active jobs.
#[derive(Default)]
pub(super) struct Prefetch {
    pub(super) queue: Mutex<PrefetchQueue>,
    pub(super) ready: Notify,
}

#[derive(Default)]
pub(super) struct PrefetchQueue {
    pub(super) urls: VecDeque<Arc<str>>,
    /// Each URL in `urls`, and where to show it once it's decoded, when it
    /// isn't for the disk alone.
    pub(super) queued: HashMap<Arc<str>, Option<UnboundedSender<Event>>>,
}

impl Prefetch {
    pub(super) fn enqueue(&self, loads: &PictureLoads, urls: Vec<String>) {
        self.queue_urls(loads, urls, false, None);
    }

    /// Queues `urls` ahead of the rest.
    pub(super) fn nearby(&self, loads: &PictureLoads, urls: Vec<String>) {
        self.queue_urls(loads, urls, true, None);
    }

    /// Queues `urls` to be decoded and shown to `events` as well as kept.
    pub(super) fn warm(
        &self,
        loads: &PictureLoads,
        urls: Vec<String>,
        events: &UnboundedSender<Event>,
    ) {
        self.queue_urls(loads, urls, false, Some(events));
    }

    fn queue_urls(
        &self,
        loads: &PictureLoads,
        mut urls: Vec<String>,
        nearby: bool,
        events: Option<&UnboundedSender<Event>>,
    ) {
        if nearby {
            urls.reverse();
        }
        {
            // Queue before pending is the only nested lock order here and
            // in `next`; foreground jobs never need the queue lock.
            let mut queue = locked(&self.queue);
            let mut pending = locked(&loads.pending);
            let failed = locked(&loads.failed);
            for url in urls {
                if let Some(waiting) = pending.get_mut(&url) {
                    if waiting.events.is_none() {
                        waiting.events = events.cloned();
                    }
                    continue;
                }
                if failed.contains(&url) {
                    if let Some(events) = events {
                        let _ = events.send(Event::Media(MediaEvent::NoPicture(url)));
                    }
                    continue;
                }
                // The queue and its membership map share the URL bytes.
                let url: Arc<str> = url.into();
                match queue.queued.entry(url.clone()) {
                    Entry::Occupied(mut queued) => {
                        if queued.get().is_none() {
                            queued.insert(events.cloned());
                        }
                    }
                    Entry::Vacant(place) => {
                        place.insert(events.cloned());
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
            let events = queue.queued.remove(&url).flatten();
            // Register while still holding the queue lock: overlapping
            // prefetch calls cannot slip this URL between the two maps.
            if let Some(job) = loads.register(url.to_string(), 0, events) {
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
