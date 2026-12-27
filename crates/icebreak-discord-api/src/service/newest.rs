//! Work of which only the newest asked for is wanted, such as a search as
//! its words change: what was asked for before doesn't start any more.

use std::sync::Arc;

use tokio::sync::{OwnedSemaphorePermit, Semaphore, watch};

/// One kind of such work, a few at a time.
pub struct Newest {
    asked: watch::Sender<u64>,
    turns: Arc<Semaphore>,
}

impl Newest {
    pub(super) fn new(at_once: usize) -> Arc<Self> {
        Arc::new(Self {
            asked: watch::Sender::new(0),
            turns: Arc::new(Semaphore::new(at_once)),
        })
    }

    /// Asks for another, which takes the place of those before it.
    pub fn ask(&self) -> Asked {
        let mut number = 0;
        self.asked.send_modify(|asked| {
            *asked += 1;
            number = *asked;
        });
        Asked {
            number,
            newest: self.asked.subscribe(),
            turns: self.turns.clone(),
        }
    }
}

/// One asked for.
pub struct Asked {
    number: u64,
    newest: watch::Receiver<u64>,
    turns: Arc<Semaphore>,
}

impl Asked {
    /// Whether another was asked for since.
    pub fn superseded(&self) -> bool {
        *self.newest.borrow() != self.number
    }

    /// Returns once another is asked for.
    pub async fn passed(&self) {
        let mut newest = self.newest.clone();
        if newest
            .wait_for(|asked| *asked != self.number)
            .await
            .is_err()
        {
            // The account went, and nobody can ask for another.
            std::future::pending::<()>().await;
        }
    }

    /// Waits for those started before to make room; none once another was
    /// asked for.
    pub async fn turn(&self) -> Option<OwnedSemaphorePermit> {
        tokio::select! {
            biased;
            () = self.passed() => None,
            turn = self.turns.clone().acquire_owned() => turn.ok(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn only_the_newest_gets_the_turn_that_comes_free() {
        let searches = Newest::new(1);
        let first = searches.ask();
        let turn = first.turn().await.unwrap();
        let (second, third) = (searches.ask(), searches.ask());
        assert!(first.superseded() && second.superseded() && !third.superseded());
        assert!(second.turn().await.is_none());
        let mut waiting = std::pin::pin!(third.turn());
        assert!(futures_util::poll!(&mut waiting).is_pending());
        drop(turn);
        assert!(waiting.await.is_some());
    }

    #[tokio::test]
    async fn one_waiting_gives_up_when_another_is_asked_for() {
        let searches = Newest::new(1);
        let first = searches.ask();
        let _turn = first.turn().await.unwrap();
        let second = searches.ask();
        let mut waiting = std::pin::pin!(second.turn());
        assert!(futures_util::poll!(&mut waiting).is_pending());
        searches.ask();
        assert!(waiting.await.is_none());
    }
}
