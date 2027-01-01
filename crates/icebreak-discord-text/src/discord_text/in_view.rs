//! Loading the conversations likeliest to open next among those the sidebar
//! shows, before anyone points at one: a phone has no pointer to say, and on
//! a desktop they're ready sooner than one resting could make them
//! (docs/discord/messages.md).

use super::{
    Discord, Done, UnboundedSender,
    channels::Channels,
    guesses::{AGAIN, Guess},
};
use icebreak_discord_api::media_policy::{self, PHONE};
use icebreak_discord_proto::snapshot::Status;
use std::time::{Duration, Instant};

/// How many load of each view of the list.
pub(super) const IN_VIEW: usize = if PHONE { 4 } else { 6 };
/// How long the list stays as it is before any does, so scrolling past
/// loads nothing.
const SETTLED: Duration = Duration::from_millis(150);

/// What the sidebar shows, likeliest first, and how far its loading came.
#[derive(Default)]
pub(super) struct InView {
    rooms: Vec<Guess>,
    /// The first of `rooms` not looked at yet.
    next: usize,
    /// The one loading, apart from what's pointed at, which it leaves its
    /// places.
    loading: Option<String>,
    /// When to go on: the list settles then, or another guess may start.
    due: Option<Instant>,
    /// Something waits for Icebreak to show; see [`media_policy::hidden`].
    pub(super) held: bool,
}

impl InView {
    /// Goes through the list from its start, once it's settled.
    pub(super) fn again(&mut self) {
        self.next = 0;
        self.due = Some(Instant::now() + SETTLED);
    }

    /// Waits until loading may go on; never while nothing waits for that.
    pub(super) async fn wait(&self) {
        if self.held {
            media_policy::shown().await;
        } else if let Some(due) = self.due {
            tokio::time::sleep_until(due.into()).await;
        } else {
            std::future::pending::<()>().await;
        }
    }
}

impl Channels {
    /// The sidebar shows `rooms`, likeliest to open first.
    pub(super) fn see(&mut self, mut rooms: Vec<Guess>) {
        rooms.truncate(IN_VIEW);
        if rooms != self.in_view.rooms {
            self.in_view.rooms = rooms;
            self.in_view.again();
        }
    }

    /// Starts the next one in view, one at a time and after everything a
    /// person asked for or points at. What ends a load calls this again.
    pub(super) fn next_in_view(&mut self, discord: &Discord, done: &UnboundedSender<Done>) {
        let now = Instant::now();
        if self.in_view.due.is_some_and(|due| due > now) {
            return;
        }
        self.in_view.due = None;
        while let Some(guess) = self.in_view.rooms.get(self.in_view.next).cloned() {
            let kept = self.get_mut(&guess.room);
            if kept.is_some_and(|channel| channel.opens_ready(guess.read)) {
                self.in_view.next += 1;
                continue;
            }
            if media_policy::hidden() {
                self.in_view.held = true;
                return;
            }
            let opening = self.open.as_ref().is_some_and(|open| open.asked());
            let online = discord.snapshots().borrow().status == Status::Online;
            // A connection that comes back starts over.
            let last = self.in_view.loading.take();
            let last = last.filter(|room| self.get_mut(room).is_some_and(|last| last.asked()));
            self.in_view.loading = last;
            if opening || !online || self.in_view.loading.is_some() || self.guessing() {
                return;
            }
            if !self.guesses.take_spare(now) {
                self.in_view.due = Some(now + AGAIN);
                return;
            }
            self.in_view.next += 1;
            self.warm(&guess.room, guess.read, discord, done);
            self.in_view.loading = Some(guess.room);
            return;
        }
    }
}
