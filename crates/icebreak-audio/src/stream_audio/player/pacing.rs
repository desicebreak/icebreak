//! The speakers' queue a player keeps: how much it asks for, and by when it
//! has to write the next turn. It's given its clock, as the playout is.

use std::time::{Duration, Instant};

/// The queue a player starts with: two turns.
pub(crate) const SHORT: Duration = Duration::from_millis(40);
/// The longest it grows to.
pub(crate) const LONG: Duration = Duration::from_millis(100);
const STEP: Duration = Duration::from_millis(20);
/// A turn is written this long before the speakers run out.
pub(crate) const MARGIN: Duration = Duration::from_millis(10);
/// The speakers ran dry if they're written to this long after they ran out,
/// which is past what their own report is off by.
const DRY: Duration = Duration::from_millis(5);
/// The queue shrinks a step once the speakers haven't run dry for this long.
pub(crate) const CALM: Duration = Duration::from_secs(30);
/// Turns written before the speakers can be said to have run dry: a sound
/// server may take a while to start taking sound.
const SETTLED: u32 = 50;
/// The least taken to be queued right after a turn is written.
const LEAST: Duration = Duration::from_millis(20);

/// What the speakers hold, as the player has written it. It grows when they
/// run dry, which is this thread or the sound server being late, not the
/// stream's packets: the playout's waiting covers those. They ran dry if a
/// turn comes to them, or is taken, after what was queued had run out, or if
/// they say nothing is queued right after one.
pub(crate) struct Pacing {
    queue: Duration,
    /// When what's written runs out; `None` while nothing is meant to be
    /// queued, or the speakers don't say.
    dry: Option<Instant>,
    /// Since when they haven't run dry or changed size.
    calm: Instant,
    /// Times they ran dry while sound played.
    pub(crate) underruns: u64,
    /// Turns written since they were last meant to be empty.
    written: u32,
    /// Whether they ran dry since the last turn was taken.
    ran_dry: bool,
}

impl Pacing {
    pub(crate) fn new(now: Instant) -> Self {
        Self {
            queue: SHORT,
            dry: None,
            calm: now,
            underruns: 0,
            written: 0,
            ran_dry: false,
        }
    }

    /// The queue the speakers are asked to keep.
    pub(crate) fn queue(&self) -> Duration {
        self.queue
    }

    /// When the next turn has to be written by; `None` for at once.
    pub(crate) fn deadline(&self) -> Option<Instant> {
        self.dry.and_then(|dry| dry.checked_sub(MARGIN))
    }

    /// A turn is about to be written at `now`: a longer queue for the
    /// speakers to keep, if they ran dry.
    pub(crate) fn writing(&mut self, now: Instant) -> Option<Duration> {
        self.check(now);
        if !std::mem::take(&mut self.ran_dry) {
            return None;
        }
        self.underruns += 1;
        self.calm = now;
        self.resize((self.queue + STEP).min(LONG))
    }

    /// A turn was written, by `now`, and the speakers say `latency` of sound
    /// is queued for them, its own end included.
    pub(crate) fn wrote(&mut self, now: Instant, latency: Option<Duration>) {
        // A write that returns this late waited on speakers that had nothing
        // left to play.
        self.check(now);
        self.written = self.written.saturating_add(1);
        self.ran_dry |= self.written > SETTLED && latency.is_some_and(|latency| latency.is_zero());
        // What the device adds past the queue can't be written into.
        self.dry = latency.map(|latency| now + latency.clamp(LEAST, self.queue));
    }

    fn check(&mut self, now: Instant) {
        self.ran_dry |= self.written > SETTLED && self.dry.is_some_and(|dry| now > dry + DRY);
    }

    /// Nothing is meant to be queued, as before a stream starts or while
    /// deafened: running out now says nothing.
    pub(crate) fn idle(&mut self) {
        self.dry = None;
        self.written = 0;
        self.ran_dry = false;
    }

    /// A shorter queue for the speakers to keep, once they've been calm for
    /// long enough.
    pub(crate) fn shrinks(&mut self, now: Instant) -> Option<Duration> {
        if now.saturating_duration_since(self.calm) < CALM {
            return None;
        }
        self.calm = now;
        self.resize(self.queue.saturating_sub(STEP).max(SHORT))
    }

    /// The new size, if it is one.
    fn resize(&mut self, queue: Duration) -> Option<Duration> {
        if queue == self.queue {
            return None;
        }
        self.queue = queue;
        Some(queue)
    }
}
