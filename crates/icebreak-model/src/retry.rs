//! When a download that failed is tried again, the same for every network:
//! a connection that dropped is no reason to tell a person their picture,
//! video or sound can't be had.

use std::time::Duration;

/// The waits before each new try; the last goes on for the rest.
const WAITS: [Duration; 6] = [
    Duration::from_millis(100),
    Duration::from_millis(400),
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(5),
    Duration::from_secs(10),
];
/// How often a server may fail to answer for a file before it counts as one
/// it can't give.
const REFUSALS: u32 = 4;
/// How often a download others wait behind is tried again.
const FEW: u32 = 3;

/// A failure that may pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Passing {
    /// The server is out of reach, or stopped partway.
    Unreachable,
    /// The server answered that it failed.
    Failing,
    /// The server asked to be asked less.
    Slowed,
}

impl Passing {
    /// What an HTTP error status says; none when asking again changes
    /// nothing.
    pub fn of_status(status: u16) -> Option<Self> {
        match status {
            429 => Some(Self::Slowed),
            408 | 500..=599 => Some(Self::Failing),
            _ => None,
        }
    }
}

/// The tries of one download.
#[derive(Clone, Copy, Debug)]
pub struct Tries {
    few: bool,
    tries: u32,
    failing: u32,
}

impl Tries {
    /// For a file someone waits for: out of reach, it's tried until it
    /// comes, or until what wanted it is gone and drops the download.
    pub fn while_wanted() -> Self {
        Self {
            few: false,
            tries: 0,
            failing: 0,
        }
    }

    /// For a file that others wait behind, given up after a few tries. A
    /// server that asked to be asked less isn't asked again.
    pub fn few() -> Self {
        Self {
            few: true,
            ..Self::while_wanted()
        }
    }

    /// How long to wait before trying again, or none to give up.
    pub fn after(&mut self, failure: Passing) -> Option<Duration> {
        self.failing += u32::from(failure == Passing::Failing);
        let over = self.few && (self.tries >= FEW || failure == Passing::Slowed);
        if over || self.failing > REFUSALS {
            return None;
        }
        let wait = WAITS[(self.tries as usize).min(WAITS.len() - 1)];
        self.tries += 1;
        Some(wait)
    }

    /// Part of the file came, so the next wait is short again.
    pub fn progressed(&mut self) {
        self.tries = 0;
        self.failing = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_someone_waits_for_is_tried_until_it_comes() {
        let mut tries = Tries::while_wanted();
        let waits: Vec<_> = (0..100)
            .map(|_| tries.after(Passing::Unreachable).expect("tried again"))
            .collect();
        assert_eq!(waits[0], WAITS[0], "a dropped connection is tried at once");
        assert_eq!(waits[99], WAITS[5]);
        tries.progressed();
        assert_eq!(tries.after(Passing::Unreachable), Some(WAITS[0]));
    }

    #[test]
    fn a_server_that_keeps_failing_is_given_up() {
        let mut tries = Tries::while_wanted();
        let tried = (0..100)
            .take_while(|_| tries.after(Passing::Failing).is_some())
            .count();
        assert_eq!(tried, REFUSALS as usize);
    }

    #[test]
    fn what_others_wait_behind_gets_a_few_tries() {
        let mut tries = Tries::few();
        let tried = (0..100)
            .take_while(|_| tries.after(Passing::Unreachable).is_some())
            .count();
        assert_eq!(tried, FEW as usize);
        assert_eq!(Tries::few().after(Passing::Slowed), None);
    }

    #[test]
    fn only_statuses_that_may_change_are_asked_again() {
        assert_eq!(Passing::of_status(503), Some(Passing::Failing));
        assert_eq!(Passing::of_status(429), Some(Passing::Slowed));
        assert_eq!(Passing::of_status(404), None);
        assert_eq!(Passing::of_status(403), None);
    }
}
