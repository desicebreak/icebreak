//! Which channels the pointer has loading ahead of a click, and how many: a
//! guess is a request Discord sees, so few run at once, sweeping down the
//! lists runs out of them, and a press goes before all of them
//! (docs/discord/messages.md).

use super::{Discord, Done, UnboundedSender, channels::Channels};
use std::time::{Duration, Instant};

/// How many guesses load at once. They have as many places of their own
/// among the channels kept, so a wrong one costs nobody a channel visited.
pub(super) const GUESSES: usize = 2;
/// How many guesses may start in a row, and how long until another may.
const BURST: u32 = 10;
/// How many of those the list in view leaves to what's pointed at.
const POINTED: u32 = 4;
pub(super) const AGAIN: Duration = Duration::from_secs(1);

/// A room that may open next, and the last message read there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Guess {
    pub(super) room: String,
    pub(super) read: Option<u64>,
}

pub(super) struct Guesses {
    /// The rooms guessed that were loading as this last looked.
    loading: Vec<String>,
    /// The latest room guessed while as many loaded as may: its turn is next.
    waiting: Option<Guess>,
    /// How many may still start, as of `counted`.
    left: u32,
    counted: Option<Instant>,
}

impl Default for Guesses {
    fn default() -> Self {
        Self {
            loading: vec![],
            waiting: None,
            left: BURST,
            counted: None,
        }
    }
}

impl Guesses {
    /// Takes one of the guesses that may start, if any is left.
    fn take(&mut self, now: Instant) -> bool {
        self.count(now);
        let some = self.left > 0;
        self.left = self.left.saturating_sub(1);
        some
    }

    /// Takes one for something nobody pointed at, if there are enough.
    pub(super) fn take_spare(&mut self, now: Instant) -> bool {
        self.count(now);
        self.left > POINTED && self.take(now)
    }

    /// Gives back those that came with time.
    fn count(&mut self, now: Instant) {
        let counted = *self.counted.get_or_insert(now);
        let back = now.saturating_duration_since(counted).as_secs() / AGAIN.as_secs();
        self.left = self.left.saturating_add(back as u32).min(BURST);
        self.counted = Some(if self.left == BURST {
            now
        } else {
            counted + AGAIN * back as u32
        });
    }
}

impl Channels {
    /// Loads what a room opens on ahead of it, as the pointer rests on it,
    /// or presses it (`sure`), which waits for nothing.
    pub(super) fn guess(
        &mut self,
        guess: Guess,
        sure: bool,
        discord: &Discord,
        done: &UnboundedSender<Done>,
    ) {
        // Another was pointed at since.
        self.guesses.waiting = None;
        let channel = self.get_mut(&guess.room);
        if channel.is_some_and(|channel| channel.opens_ready(guess.read)) {
            return;
        }
        if sure {
            self.warm(&guess.room, guess.read, discord, done);
            return;
        }
        self.guessing();
        if self.guesses.loading.len() >= GUESSES {
            self.guesses.waiting = Some(guess);
        } else if self.guesses.take(Instant::now()) {
            self.warm(&guess.room, guess.read, discord, done);
            self.guesses.loading.push(guess.room);
        }
    }

    /// Whether any guess is still loading.
    pub(super) fn guessing(&mut self) -> bool {
        let mut loading = std::mem::take(&mut self.guesses.loading);
        loading.retain(|room| self.get_mut(room).is_some_and(|channel| channel.asked()));
        self.guesses.loading = loading;
        !self.guesses.loading.is_empty()
    }

    /// Starts the guess that waited, once one before it came, or the next in
    /// view when none did.
    pub(super) fn next_guess(&mut self, discord: &Discord, done: &UnboundedSender<Done>) {
        if let Some(guess) = self.guesses.waiting.take() {
            self.guess(guess, false, discord, done);
        }
        self.next_in_view(discord, done);
    }

    /// A conversation opens or closes: what was pointed at before that
    /// isn't where the person is going.
    pub(super) fn drop_guess(&mut self) {
        self.guesses.waiting = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sweeping_down_the_lists_runs_out_of_guesses() {
        let start = Instant::now();
        let mut guesses = Guesses::default();
        assert!((0..BURST).all(|_| guesses.take(start)));
        assert!(!guesses.take(start));
        assert!(!guesses.take(start + AGAIN / 2));
        assert!(guesses.take(start + AGAIN), "one is back");
        assert!(!guesses.take(start + AGAIN));
        let rested = start + AGAIN * 100;
        assert!((0..BURST).all(|_| guesses.take(rested)));
        assert!(!guesses.take(rested), "no more than at first");
    }

    #[test]
    fn the_list_in_view_leaves_guesses_to_the_pointer() {
        let now = Instant::now();
        let mut guesses = Guesses::default();
        let taken = (0..BURST).filter(|_| guesses.take_spare(now)).count();
        assert_eq!(taken, (BURST - POINTED) as usize);
        assert!((0..POINTED).all(|_| guesses.take(now)));
        assert!(
            !guesses.take_spare(now + AGAIN),
            "the pointer's come back first"
        );
        assert!(guesses.take_spare(now + AGAIN * (POINTED + 1)));
    }
}
