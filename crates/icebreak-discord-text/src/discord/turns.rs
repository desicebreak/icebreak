use super::*;

/// Locks `mutex`, through a poisoning: what it guards stays whole.
pub(super) fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Turns to download or decode, the newest batch asked for going first, in its
/// own order: rows scrolled past wait behind those on screen now, which go top
/// to bottom.
pub(crate) struct Turns {
    pub(super) state: Mutex<TurnState>,
}

pub(super) struct TurnState {
    pub(super) free: usize,
    /// With their batch, which can move to a newer one while it waits, in
    /// the order they came.
    pub(super) waiting: Vec<TurnWaiter>,
}

pub(super) struct TurnWaiter {
    /// A batch can be shared by several waits; cancellation names this wait
    /// alone, even if another for the same batch has since been registered.
    pub(super) identity: Arc<()>,
    pub(super) batch: Arc<AtomicU64>,
    pub(super) ready: tokio::sync::oneshot::Sender<Turn>,
}

/// Removes a queued wait as soon as its future is cancelled.
pub(super) struct QueuedTurn {
    pub(super) turns: Arc<Turns>,
    pub(super) identity: Arc<()>,
}

impl Drop for QueuedTurn {
    fn drop(&mut self) {
        self.turns
            .state()
            .waiting
            .retain(|wait| !Arc::ptr_eq(&wait.identity, &self.identity));
    }
}

/// A turn to download, passed on to the newest waiting when dropped.
/// An undelivered handoff can be disarmed without forgetting its Arc or
/// recursively returning the turn while its scheduler is locked.
pub(crate) struct Turn(Option<Arc<Turns>>);

impl Turns {
    pub(crate) fn new(turns: usize) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(TurnState {
                free: turns,
                waiting: Vec::new(),
            }),
        })
    }

    pub(super) fn state(&self) -> std::sync::MutexGuard<'_, TurnState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(crate) async fn take(self: &Arc<Self>, batch: &Arc<AtomicU64>) -> Option<Turn> {
        let (queued, waiting) = {
            let mut state = self.state();
            if state.free > 0 {
                state.free -= 1;
                return Some(Turn(Some(self.clone())));
            }
            let (ready, waiting) = tokio::sync::oneshot::channel();
            let identity = Arc::new(());
            state.waiting.push(TurnWaiter {
                identity: identity.clone(),
                batch: batch.clone(),
                ready,
            });
            (
                QueuedTurn {
                    turns: self.clone(),
                    identity,
                },
                waiting,
            )
        };
        // Keep the registration across the await, including cancellation.
        // If a granted turn has not yet been read, dropping the receiver
        // returns it after this registration releases the state lock.
        let turn = waiting.await.ok();
        drop(queued);
        turn
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        let Some(turns) = self.0.take() else { return };
        let mut state = turns.state();
        let batch = |waiting: &TurnWaiter| waiting.batch.load(Ordering::Relaxed);
        while let Some(newest) = state.waiting.iter().map(batch).max() {
            let next = state
                .waiting
                .iter()
                .position(|waiting| batch(waiting) == newest)
                .expect("the newest batch waits");
            let waiting = state.waiting.remove(next);
            match waiting.ready.send(Turn(Some(turns.clone()))) {
                Ok(()) => return,
                // Cancellation raced the handoff. This drop still owns the
                // turn: disarm the undelivered copy, releasing its Arc, and
                // try the next wait without re-locking the scheduler.
                Err(mut turn) => {
                    drop(turn.0.take());
                }
            }
        }
        state.free += 1;
    }
}

/// When pictures may next be downloaded, shared by every download. Each
/// failure that may pass doubles the wait, from [`FIRST_WAIT`] to
/// [`LAST_WAIT`], and a download that works ends it, so a CDN in trouble
/// hears from Icebreak rarely rather than once per picture.
#[derive(Debug, Default)]
pub(super) struct Backoff {
    pub(super) wait: Duration,
    pub(super) until: Option<Instant>,
}

impl Backoff {
    /// When downloads may go again, if not yet at `now`.
    pub(super) fn until(&self, now: Instant) -> Option<Instant> {
        self.until.filter(|until| *until > now)
    }

    /// A download begun at `started` failed at `now`, and may work later.
    /// One begun before the wait it would set, alongside the download that
    /// set it, leaves the wait as it is.
    pub(super) fn failed(&mut self, started: Instant, now: Instant) {
        if self.until.is_some_and(|until| until > started) {
            return;
        }
        self.wait = (self.wait * 2).clamp(FIRST_WAIT, LAST_WAIT);
        // Spread, so Icebreaks that failed together don't come back together.
        self.until = Some(now + self.wait.mul_f64(rand::random_range(0.5..1.0)));
    }

    pub(super) fn succeeded(&mut self) {
        *self = Self::default();
    }
}
