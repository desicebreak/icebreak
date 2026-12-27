//! When memory counts as short, and when it no longer does. The times and the
//! readings are handed in, so the rules are tested without a short machine.

use std::time::{Duration, Instant};

use crate::Source;

/// How long after the last warning memory is still short.
const QUIET: Duration = Duration::from_secs(10);
/// The longest [`QUIET`] grows to while warnings keep coming back.
const LONGEST_QUIET: Duration = Duration::from_secs(80);
/// A warning this soon after memory stopped being short is the same trouble
/// back again.
const BACK_WITHIN: Duration = Duration::from_secs(60);
/// With this share of memory available there's enough, whatever stalls: a
/// machine with much memory in use works well far below a fifth.
const SHORT_BELOW_PERCENT: u64 = 10;
/// The share of memory that has to be free before it stops being short.
const LEAVE_FREE_PERCENT: u64 = 15;
/// How long to wait before looking again when it's quiet and too little is
/// free.
const LOOK_AGAIN: Duration = Duration::from_secs(5);

/// Whether a warning from `source` means memory is short, with `free` percent
/// of it available. On Linux tasks also stall while other programs are read
/// back from swap, with plenty available: what Icebreak could give back is
/// no help then, and it would only have to load it again.
pub(crate) fn believed(source: Source, free: Option<u64>) -> bool {
    let guessed = cfg!(any(target_os = "linux", windows))
        && matches!(source, Source::Stalls | Source::System);
    !guessed || free.is_none_or(|free| free < SHORT_BELOW_PERCENT)
}

#[derive(Default)]
pub(crate) struct Policy {
    short: Option<Episode>,
    /// When it last stopped being short.
    left: Option<Instant>,
    /// [`QUIET`], doubled each time it comes back within [`BACK_WITHIN`].
    quiet: Option<Duration>,
    times: u32,
}

#[derive(Clone, Copy)]
pub(crate) struct Episode {
    pub source: Source,
    pub since: Instant,
    /// The last warning.
    last: Instant,
}

/// What a look at a short machine finds.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Look {
    /// Still short: look again after this long.
    Wait(Duration),
    /// No longer short, after this long.
    Left(Duration),
}

impl Policy {
    /// The system said memory is short. True when it wasn't before.
    pub fn warned(&mut self, source: Source, now: Instant) -> bool {
        if let Some(episode) = &mut self.short {
            episode.last = now;
            return false;
        }
        let back = self
            .left
            .is_some_and(|left| now.duration_since(left) < BACK_WITHIN);
        self.quiet = back.then(|| (self.quiet.unwrap_or(QUIET) * 2).min(LONGEST_QUIET));
        self.short = Some(Episode {
            source,
            since: now,
            last: now,
        });
        self.times += 1;
        true
    }

    /// Whether it's still short, with `free` percent of memory available,
    /// unknown where the system doesn't say: then the quiet alone decides.
    pub fn look(&mut self, free: Option<u64>, now: Instant) -> Look {
        let Some(episode) = self.short else {
            return Look::Left(Duration::ZERO);
        };
        let quiet = self.quiet.unwrap_or(QUIET);
        let heard = now.duration_since(episode.last);
        if heard < quiet {
            return Look::Wait(quiet - heard);
        }
        if free.is_some_and(|free| free < LEAVE_FREE_PERCENT) {
            return Look::Wait(LOOK_AGAIN);
        }
        self.short = None;
        self.left = Some(now);
        Look::Left(now.duration_since(episode.since))
    }

    pub fn short(&self) -> Option<Episode> {
        self.short
    }

    /// How many times memory has been short since start.
    pub fn times(&self) -> u32 {
        self.times
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(start: Instant, seconds: u64) -> Instant {
        start + Duration::from_secs(seconds)
    }

    #[test]
    #[cfg(any(target_os = "linux", windows))]
    fn stalls_with_plenty_available_are_another_programs() {
        for source in [Source::Stalls, Source::System] {
            assert!(!believed(source, Some(40)));
            assert!(!believed(source, Some(SHORT_BELOW_PERCENT)));
            assert!(believed(source, Some(SHORT_BELOW_PERCENT - 1)));
            assert!(believed(source, None));
        }
        assert!(believed(Source::VideoMemory, Some(90)));
        assert!(believed(Source::Test, Some(90)));
    }

    #[test]
    fn a_warning_makes_memory_short_once() {
        let (mut policy, start) = (Policy::default(), Instant::now());
        assert!(policy.short().is_none());
        assert!(policy.warned(Source::Stalls, start));
        assert!(!policy.warned(Source::LowMemory, at(start, 1)));
        let episode = policy.short().unwrap();
        assert_eq!((episode.source, episode.since), (Source::Stalls, start));
        assert_eq!(policy.times(), 1);
    }

    #[test]
    fn it_stays_short_while_warned_and_while_little_is_free() {
        let (mut policy, start) = (Policy::default(), Instant::now());
        policy.warned(Source::Stalls, start);
        policy.warned(Source::Stalls, at(start, 8));
        assert_eq!(
            policy.look(Some(60), at(start, 10)),
            Look::Wait(Duration::from_secs(8))
        );
        // Quiet, but too little is free.
        let free = Some(LEAVE_FREE_PERCENT - 1);
        assert_eq!(policy.look(free, at(start, 30)), Look::Wait(LOOK_AGAIN));
        assert!(policy.short().is_some());
    }

    #[test]
    fn it_leaves_after_the_quiet_with_enough_free_or_unknown() {
        for free in [Some(LEAVE_FREE_PERCENT), Some(90), None] {
            let (mut policy, start) = (Policy::default(), Instant::now());
            policy.warned(Source::System, start);
            assert_eq!(
                policy.look(free, at(start, 9)),
                Look::Wait(Duration::from_secs(1))
            );
            assert_eq!(
                policy.look(free, at(start, 10)),
                Look::Left(Duration::from_secs(10))
            );
            assert!(policy.short().is_none());
        }
    }

    #[test]
    fn warnings_that_keep_coming_back_stop_it_flapping() {
        let (mut policy, start) = (Policy::default(), Instant::now());
        let mut changes = 0;
        let mut entered_last = 0;
        // A warning every 15 s for ten minutes, looking each second.
        for second in 0..600 {
            if second % 15 == 0 && policy.warned(Source::Stalls, at(start, second)) {
                changes += 1;
                entered_last = second;
            }
            if policy.short().is_some() {
                let _ = policy.look(Some(50), at(start, second));
            }
        }
        // Once the quiet has grown past the gap, it stays short.
        assert_eq!((changes, entered_last), (2, 15));
        assert!(policy.short().is_some());
        // And the quiet goes back to its start after a calm spell.
        assert_eq!(
            policy.look(Some(50), at(start, 700)),
            Look::Left(Duration::from_secs(685))
        );
        assert!(policy.warned(Source::Stalls, at(start, 900)));
        assert_eq!(policy.look(Some(50), at(start, 900)), Look::Wait(QUIET));
    }
}
