//! Away detection backed by `rune::power::system_idle_time()` (with the
//! desktop's own reading where Rune has none, `idle`) and window input
//! timestamps, matching Discord's idle threshold and telling the core
//! via `Action::Inactive`.

use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use icebreak_app_state::Action;
use rune::{Tx, WakeKey};

use crate::window::Window;

/// How long without input before telling Discord nobody is using the computer.
pub const QUIET: Duration = Duration::from_secs(15);

/// How often to re-check while quiet when the OS reports system idle time.
const POLL: Duration = Duration::from_secs(10);

/// Tolerance between consecutive idle readings (milliseconds).
const SLACK_MS: u64 = 2_000;

const AWAY_WAKE: WakeKey = WakeKey::new(0x6177_6179_636b);

/// When the user last interacted with the window, in Unix milliseconds.
static LAST_USE: AtomicU64 = AtomicU64::new(0);

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

/// Records window input activity (keys, etc.) without triggering a redraw.
pub(crate) fn mark_used() {
    LAST_USE.store(unix_ms(), Ordering::Relaxed);
}

#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    Busy(Duration),
    Quiet(u64),
    Back,
    Away,
}

fn last_input(window: u64, system: Option<Duration>, now_ms: u64) -> u64 {
    system.map_or(window, |idle| {
        window.max(now_ms.saturating_sub(idle.as_millis() as u64))
    })
}

fn judge(quiet_since: Option<u64>, last: u64, now_ms: u64) -> Verdict {
    match quiet_since {
        None => {
            let quiet = Duration::from_millis(now_ms.saturating_sub(last));
            if quiet < QUIET {
                Verdict::Busy(QUIET - quiet)
            } else {
                Verdict::Quiet(last)
            }
        }
        Some(since) if last > since + SLACK_MS => Verdict::Back,
        Some(_) => Verdict::Away,
    }
}

pub(crate) trait WindowAway {
    /// Checks `rune::power::system_idle_time()` and window activity, updating
    /// `Action::Inactive` when the idle state flips. Only runs when a real OS
    /// window exists so headless tests stay deterministic and never spin.
    fn poll_away(&mut self, now: f64, tx: &mut Tx);
    fn set_inactive(&mut self, inactive: bool, since: u64, now: f64, tx: &mut Tx);
}

impl WindowAway for Window {
    fn poll_away(&mut self, now: f64, tx: &mut Tx) {
        if !self.around.has_window() {
            return;
        }
        if self.away.next_check.is_none() {
            mark_used();
            let due = now + QUIET.as_secs_f64();
            self.away.next_check = Some(due);
            tx.wake_at_key(AWAY_WAKE, due);
            return;
        }
        let now_ms = unix_ms();
        let last_win = LAST_USE.load(Ordering::Relaxed);
        // Fast path: if the user just interacted in the window while away, return immediately.
        if self.away.inactive && last_win > self.away.since + SLACK_MS {
            self.set_inactive(false, 0, now, tx);
            return;
        }
        let Some(due) = self.away.next_check else {
            return;
        };
        if now < due {
            return;
        }
        let mut system = crate::shell::system_idle_time();
        if system.is_none() && icebreak_rune_kit::idle::APPLIES {
            let desktop = self.around.shared();
            match self.away.fallback.read(desktop, self.client.runtime()) {
                icebreak_rune_kit::idle::Reading::Pending => {
                    tx.wake_at_key(AWAY_WAKE, now + icebreak_rune_kit::idle::AGAIN);
                    return;
                }
                icebreak_rune_kit::idle::Reading::Idle(idle) => system = idle,
            }
        }
        let last = last_input(last_win, system, now_ms);
        let quiet_since = self.away.inactive.then_some(self.away.since);
        match judge(quiet_since, last, now_ms) {
            Verdict::Busy(wait) => {
                let next = now + wait.as_secs_f64().max(1.0);
                self.away.next_check = Some(next);
                tx.wake_at_key(AWAY_WAKE, next);
            }
            Verdict::Quiet(since) => {
                self.set_inactive(true, since, now, tx);
                if system.is_some() {
                    let next = now + POLL.as_secs_f64();
                    self.away.next_check = Some(next);
                    tx.wake_at_key(AWAY_WAKE, next);
                } else {
                    self.away.next_check = None;
                }
            }
            Verdict::Away => {
                if system.is_some() {
                    let next = now + POLL.as_secs_f64();
                    self.away.next_check = Some(next);
                    tx.wake_at_key(AWAY_WAKE, next);
                } else {
                    self.away.next_check = None;
                }
            }
            Verdict::Back => {
                self.set_inactive(false, 0, now, tx);
            }
        }
    }

    fn set_inactive(&mut self, inactive: bool, since: u64, now: f64, tx: &mut Tx) {
        self.away.inactive = inactive;
        self.away.since = since;
        self.client.dispatch(Action::Inactive {
            since: inactive.then_some(since),
            show_idle: self.prefs.show_idle,
        });
        if !inactive {
            let next = now + QUIET.as_secs_f64();
            self.away.next_check = Some(next);
            tx.wake_at_key(AWAY_WAKE, next);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn judge_transitions_between_busy_quiet_away_and_back() {
        let now = 30_000;
        assert_eq!(
            judge(None, 25_000, now),
            Verdict::Busy(Duration::from_secs(10))
        );
        assert_eq!(judge(None, 10_000, now), Verdict::Quiet(10_000));
        assert_eq!(judge(Some(10_000), 11_500, now), Verdict::Away);
        assert_eq!(judge(Some(10_000), 13_000, now), Verdict::Back);
    }

    #[test]
    fn last_input_prefers_later_of_window_and_system() {
        assert_eq!(
            last_input(10_000, Some(Duration::from_secs(2)), 20_000),
            18_000
        );
        assert_eq!(
            last_input(19_000, Some(Duration::from_secs(5)), 20_000),
            19_000
        );
        assert_eq!(last_input(12_000, None, 20_000), 12_000);
    }
}
