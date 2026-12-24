use super::*;

impl OpenChannel {
    /// Opens a channel, or a thread `beside` the open channel, and starts
    /// loading its latest messages before publishing the timeline.
    pub(in super::super) fn open(
        discord: &Discord,
        room: &str,
        beside: bool,
        done: &UnboundedSender<Done>,
        previews: SharedPreviews,
    ) -> Option<Self> {
        let mut open = Self::new(room)?;
        open.previews = previews;
        if let Some(parent) = discord
            .snapshots()
            .borrow()
            .servers
            .iter()
            .find(|server| server.id == open.guild)
            .and_then(|server| server.channel(&open.channel))
            .filter(|channel| channel.thread.is_some())
            .and_then(|thread| thread.parent.clone())
        {
            open.members_of = parent;
        }
        if beside {
            discord.beside(&open.guild, Some(&open.channel));
        } else {
            discord.view(&open.guild, Some(&open.channel));
        }
        open.load(discord, done, Load::Latest);
        Some(open)
    }

    pub(in super::super) fn new(room: &str) -> Option<Self> {
        let (guild, channel) = discord::parse_room(room)?;
        Some(Self {
            room: room.to_owned(),
            guild: guild.to_owned(),
            channel: channel.to_owned(),
            members_of: channel.to_owned(),
            shown: Run::default(),
            latest: None,
            cut: false,
            pending: Vec::new(),
            sent: HashSet::new(),
            deleted: HashSet::new(),
            reacting: Arc::default(),
            loading_earlier: false,
            loading_later: false,
            focusing: false,
            generation: 0,
            loaded: false,
            synced: false,
            latest_request: None,
            pictures: HashMap::new(),
            requested: HashSet::new(),
            visible: HashSet::new(),
            warmed: HashSet::new(),
            originals: HashMap::new(),
            previews: SharedPreviews::default(),
            rendered: HashMap::new(),
            rendered_with: Rendering::default(),
            topic_sent: None,
            prefetched: false,
            ahead: None,
            opens_at: None,
            tasks: JoinSet::new(),
        })
    }

    /// Its newest `count` messages, oldest first, while they're as Discord
    /// has them: a channel that may have missed live events has none.
    pub(in super::super) fn newest(&self, count: usize) -> Option<Vec<Message>> {
        if !self.synced {
            return None;
        }
        let run = self.latest.as_ref().unwrap_or(&self.shown);
        let skip = run.messages.len().saturating_sub(count);
        Some(run.messages.values().skip(skip).cloned().collect())
    }

    /// A window of older messages shows in place of the newest.
    pub fn detached(&self) -> bool {
        self.latest.is_some()
    }

    /// How the shown messages reach the channel's ends, for
    /// [`RoomEvent::HistoryLoaded`].
    pub(in super::super) fn history(&self) -> History {
        History::Loaded {
            start: self.shown.complete,
            present: !self.detached(),
        }
    }

    /// Loads the latest page again, after missing live events.
    pub fn refresh(&mut self, discord: &Discord, done: &UnboundedSender<Done>) {
        self.load(discord, done, Load::Latest);
    }

    /// Its latest page is still to come, so messages newer than those it
    /// kept may be missing. Offline, what's kept is all there is for now.
    pub(in super::super) fn latest_due(&self, discord: &Discord) -> bool {
        !self.synced
            && !matches!(
                discord.snapshots().borrow().status,
                Status::Offline(_) | Status::Stopped { .. }
            )
    }

    /// Live events may have gone by without it: offline, or behind on
    /// them. It loads its latest page again when it next opens.
    pub(in super::super) fn missed(&mut self) {
        self.synced = false;
        self.latest_request = None;
        self.ahead = None;
    }

    /// Loads the page before the oldest shown message, unless one is on
    /// its way already; `false` when the first message is loaded, so there
    /// is none.
    pub fn earlier(&mut self, discord: &Discord, done: &UnboundedSender<Done>) -> bool {
        if self.shown.complete {
            return false;
        }
        if !std::mem::replace(&mut self.loading_earlier, true) {
            self.load(discord, done, Load::Earlier);
        }
        true
    }

    /// Loads the page after the window's newest message, unless one is on
    /// its way already; `false` when no window shows, or it reached the
    /// newest messages kept, which then show with it.
    pub fn later(&mut self, discord: &Discord, done: &UnboundedSender<Done>) -> bool {
        self.join();
        if !self.detached() {
            return false;
        }
        if !std::mem::replace(&mut self.loading_later, true) {
            self.load(discord, done, Load::Later);
        }
        true
    }

    /// Asks for the messages around the snowflake `order`, which show in
    /// place of the rest once they come. Pages on their way are dropped.
    /// Returns `false` without asking when the newest messages showing
    /// reach back to it, as those kept on disk may when a channel opens
    /// with few unread: they're what shows around it.
    pub fn around(&mut self, discord: &Discord, done: &UnboundedSender<Done>, order: u64) -> bool {
        if self.reaches(order) {
            return false;
        }
        self.replaced();
        self.focusing = true;
        if !self.open_ahead(done, order) {
            self.load(discord, done, Load::Around(order));
        }
        true
    }

    /// Whether the newest messages show, from before `order` on.
    pub(in super::super) fn reaches(&self, order: u64) -> bool {
        self.loaded
            && !self.detached()
            && !self.focusing
            && (self.shown.complete || self.earliest().is_some_and(|earliest| earliest <= order))
    }

    /// Shows the channel's newest messages again in place of a window, as
    /// they were kept. A window on its way is dropped.
    pub fn present(&mut self) {
        let window = std::mem::take(&mut self.shown);
        if let Some(latest) = self.rejoin(window) {
            self.shown = latest;
            self.replaced();
        } else if self.focusing {
            self.replaced();
        }
    }

    /// Takes the newest messages kept behind `window`: a window cut from
    /// them goes back in front of them, the newest a closed channel keeps
    /// of both. Without a window, `window` is what shows, and stays.
    pub(super) fn rejoin(&mut self, window: Run) -> Option<Run> {
        let Some(mut latest) = self.latest.take() else {
            self.shown = window;
            return None;
        };
        if std::mem::take(&mut self.cut) {
            latest.complete = window.complete;
            latest.hidden = window.hidden;
            latest.messages.extend(window.messages);
            latest.keep_newest(KEPT_MESSAGES);
        }
        Some(latest)
    }

    /// What shows is replaced: pages on their way are for what showed before.
    pub(super) fn replaced(&mut self) {
        self.generation += 1;
        self.loading_earlier = false;
        self.loading_later = false;
        self.focusing = false;
    }

    /// The oldest message Discord sent that shows, or not; earlier history
    /// is before it.
    pub(in super::super) fn earliest(&self) -> Option<u64> {
        self.shown.earliest()
    }

    pub(super) fn load(&mut self, discord: &Discord, done: &UnboundedSender<Done>, load: Load) {
        // Offline, as while starting from the saved account, the latest page
        // loads once Discord is back, rather than failing now.
        if load == Load::Latest
            && (self.latest_request.is_some()
                || discord.snapshots().borrow().status != Status::Online)
        {
            return;
        }
        let anchor = match load {
            Load::Latest => None,
            Load::Earlier => self.earliest(),
            Load::Later => self.shown.messages.keys().next_back().copied(),
            Load::Around(order) => Some(order),
        }
        .map(|order| order.to_string());
        let (discord, done) = (discord.clone(), done.clone());
        let (room, guild, channel) = (self.room.clone(), self.guild.clone(), self.channel.clone());
        let generation = if load == Load::Latest {
            use std::sync::atomic::{AtomicU64, Ordering};
            static NEXT: AtomicU64 = AtomicU64::new(1);
            let ticket = NEXT.fetch_add(1, Ordering::Relaxed);
            self.latest_request = Some(ticket);
            ticket
        } else {
            self.generation
        };
        self.tasks.spawn(async move {
            let span = match (load, anchor.as_deref()) {
                (Load::Earlier, Some(id)) => Span::Before(id),
                (Load::Later, Some(id)) => Span::After(id),
                (Load::Around(_), Some(id)) => Span::Around(id),
                _ => Span::Latest,
            };
            let result = discord
                .history(&guild, &channel, span)
                .await
                .map_err(|error| error.to_string());
            let _ = done.send(Done::History {
                room,
                load,
                generation,
                result,
            });
        });
    }

    /// Takes in a page that came. A window that reaches the newest messages
    /// kept joins them; one that grows past [`KEPT_MESSAGES`] with earlier
    /// pages lets go of its newest, below the rows on screen, which load
    /// again.
    pub fn loaded(&mut self, load: Load, page: Page) {
        self.loaded = true;
        match load {
            Load::Latest => {
                self.synced = true;
                let run = self.latest.as_mut().unwrap_or(&mut self.shown);
                run.fit(&page);
                // Only a page that's the whole channel says where it starts:
                // older messages kept stay before a full one.
                if !page.full {
                    run.complete = true;
                }
                let detached = self.latest.is_some();
                for message in page.messages {
                    if detached {
                        self.insert_latest(message);
                    } else {
                        self.insert(message);
                    }
                }
                let run = self.latest.as_mut().unwrap_or(&mut self.shown);
                if let Some(oldest) = page.oldest
                    && run
                        .messages
                        .keys()
                        .next()
                        .is_none_or(|&first| oldest < first)
                {
                    run.hidden = Some(oldest);
                }
            }
            Load::Earlier => {
                self.loading_earlier = false;
                self.shown.started(&page);
                for message in page.messages {
                    self.insert(message);
                }
                // Scrolled up past what it keeps, the timeline becomes a
                // window of its oldest messages, as Discord's client's does
                // past 120: those after them are kept behind it, following
                // live events, and show again as it's scrolled down or Jump
                // to present is clicked, which shows now.
                if !self.detached()
                    && let Some(&cut) = self.shown.messages.keys().nth(KEPT_MESSAGES)
                {
                    let mut newest = Run {
                        messages: self.shown.messages.split_off(&cut),
                        ..Run::default()
                    };
                    newest.keep_newest(KEPT_MESSAGES);
                    self.latest = Some(newest);
                    self.cut = true;
                }
                if self.detached() {
                    while self.shown.messages.len() > KEPT_MESSAGES {
                        self.shown.messages.pop_last();
                    }
                }
            }
            Load::Later => {
                self.loading_later = false;
                for message in page.messages {
                    self.insert(message);
                }
                // A short page reaches the newest message. The window keeps
                // its oldest: they're above the rows on screen, which would
                // move if they went.
                if !page.full {
                    self.attach();
                }
            }
            Load::Around(_) => {
                self.focusing = false;
                let shown = std::mem::take(&mut self.shown);
                self.latest = Some(
                    self.rejoin(shown)
                        .unwrap_or_else(|| std::mem::take(&mut self.shown)),
                );
                self.shown.started(&Page {
                    messages: vec![],
                    ..page
                });
                for message in page.messages {
                    self.insert(message);
                }
                // It reaches the newest message, so it isn't a window: the
                // newest kept, and the latest page when it comes, join it.
                if page.newest {
                    self.attach();
                }
            }
        }
        self.join();
    }

    /// Once the window reaches the newest messages kept, they show with it.
    pub(super) fn join(&mut self) {
        let reached = self.latest.as_ref().is_some_and(|latest| {
            match (
                self.shown.messages.keys().next_back(),
                latest.messages.keys().next(),
            ) {
                (Some(newest), Some(oldest)) => newest >= oldest,
                _ => false,
            }
        });
        if reached {
            self.attach();
        }
    }

    /// The window reaches the present: the newest messages kept join it,
    /// newer as they are for following live events.
    fn attach(&mut self) {
        self.cut = false;
        if let Some(latest) = self.latest.take() {
            for (order, message) in latest.messages {
                self.rendered.remove(&order);
                self.shown.messages.insert(order, message);
            }
        }
    }

    /// Keeps recent message metadata when closing, of the channel's newest
    /// messages: a window goes. Decoded previews are owned by the shared
    /// byte-bounded cache.
    pub(in super::super) fn shelve(&mut self) {
        self.present();
        self.ahead = None;
        self.opens_at = None;
        self.trim();
        self.pictures.clear();
        self.requested.clear();
        self.visible.clear();
        self.warmed.clear();
        // Keep in-flight original lookups so reopening doesn't duplicate them;
        // failed lookups retry next time the channel opens.
        self.originals.retain(|_, failed| !*failed);
        // Keep rendered rows that don't hold decoded previews so reopening a
        // recent channel avoids re-rendering text messages. Drop rows whose
        // attachments carry a preview (or failed preview) so closed channels
        // never pin decoded pixels.
        let shown = &self.shown.messages;
        self.rendered.retain(|order, row| {
            shown.contains_key(order)
                && !row
                    .attachments
                    .iter()
                    .any(|attachment| attachment.preview.is_some() || attachment.preview_failed)
        });
    }

    /// Keeps only the newest [`KEPT_MESSAGES`]; the older ones load again.
    pub(in super::super) fn trim(&mut self) {
        self.latest
            .as_mut()
            .unwrap_or(&mut self.shown)
            .keep_newest(KEPT_MESSAGES);
    }
}
