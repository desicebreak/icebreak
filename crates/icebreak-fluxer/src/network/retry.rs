//! When a saved login whose instance couldn't be reached is tried again: at
//! once when the device gets a network, and besides that on a delay that
//! doubles, for a computer, which says nothing of its network.

use std::time::Duration;

use icebreak_model::link;
use tokio::time::{Instant, sleep_until};

const FIRST: Duration = Duration::from_secs(2);
const LONGEST: Duration = Duration::from_secs(300);
/// What a new network is given before it's used.
const SETTLE: Duration = Duration::from_secs(1);

pub(super) struct Retry {
    link: link::Watch,
    delay: Duration,
    at: Option<Instant>,
}

impl Retry {
    pub fn new() -> Self {
        Self {
            link: link::watch(),
            delay: FIRST,
            at: None,
        }
    }

    /// The instance couldn't be reached.
    pub fn failed(&mut self) {
        self.at = Some(Instant::now() + self.delay);
        self.delay = (self.delay * 2).min(LONGEST);
    }

    /// Signed in, signed out, or nothing to try.
    pub fn stop(&mut self) {
        self.at = None;
        self.delay = FIRST;
    }

    /// Returns when it's time to try, which it never is while there is nothing
    /// to try or no network. Cancel-safe.
    pub async fn due(&mut self) {
        loop {
            let when = self.at.filter(|_| self.link.online());
            let wait = async {
                match when {
                    Some(when) => sleep_until(when).await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                // A new network first: it gets its moment even when the try's
                // own time passed without one.
                biased;
                online = self.link.changed() => {
                    if online && self.at.is_some() {
                        self.at = Some(Instant::now() + SETTLE);
                        self.delay = FIRST;
                    }
                }
                () = wait => {
                    self.at = None;
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::time::timeout;

    // One test: the link is the process's, so two would hear each other's.
    #[tokio::test(start_paused = true)]
    async fn a_try_waits_longer_each_time_and_not_at_all_for_a_new_network() {
        let mut retry = Retry::new();
        let long = Duration::from_secs(3600);
        assert!(timeout(long, retry.due()).await.is_err(), "nothing to try");
        let mut waited = Vec::new();
        for _ in 0..10 {
            retry.failed();
            let from = Instant::now();
            retry.due().await;
            waited.push((Instant::now() - from).as_secs());
        }
        assert_eq!(waited, [2, 4, 8, 16, 32, 64, 128, 256, 300, 300]);

        retry.failed();
        link::lost();
        assert!(timeout(long, retry.due()).await.is_err(), "no network");
        link::available();
        let from = Instant::now();
        retry.due().await;
        assert_eq!(Instant::now() - from, SETTLE);

        retry.failed();
        retry.stop();
        assert!(timeout(long, retry.due()).await.is_err(), "stopped");
    }
}
