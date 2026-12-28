//! What goes once nobody has used the app for a while: pages that come back by
//! themselves, faster than anyone notices, as they're next needed. Pictures,
//! previews and rooms stay, so coming back finds everything where it was.

use std::{
    sync::{Condvar, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

/// How long nobody may have used the app. Looking at another window for a
/// moment costs nothing on the way back.
const REST: Duration = Duration::from_secs(10);

struct Use {
    now: bool,
    /// How many times it changed.
    turn: u64,
}

static USE: Mutex<Use> = Mutex::new(Use {
    now: false,
    turn: 0,
});
static CHANGED: Condvar = Condvar::new();

fn current() -> MutexGuard<'static, Use> {
    USE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Someone is using the app, or no longer is. Meanwhile what decoding left
/// stays: a thread that allocates as the heap goes back waits until it's done,
/// 20 ms and more with a large heap. Once nobody has for [`REST`], the free
/// heap and the program's mapped files go.
pub fn in_use(now: bool) {
    let turn = {
        let mut current = current();
        if current.now == now {
            return;
        }
        current.now = now;
        current.turn += 1;
        current.turn
    };
    CHANGED.notify_all();
    if now || !cfg!(all(target_os = "linux", target_env = "gnu")) {
        return;
    }
    let rest = move || {
        if stays_unused(turn, REST) {
            give_back();
        }
    };
    if let Err(error) = std::thread::Builder::new()
        .name("icebreak-memory".to_owned())
        .spawn(rest)
    {
        tracing::warn!(%error, "the free memory stays");
    }
}

/// Waits for `rest`, and says whether nothing changed since `turn`.
fn stays_unused(turn: u64, rest: Duration) -> bool {
    let (current, _) = CHANGED
        .wait_timeout_while(current(), rest, |current| current.turn == turn)
        .unwrap_or_else(PoisonError::into_inner);
    current.turn == turn
}

/// Gives back what comes back by itself, at once.
pub fn give_back() {
    crate::leftovers::let_go();
    let started = Instant::now();
    let heap_bytes = crate::heap::release();
    let mapped_bytes = crate::mapped::release();
    let took_us = started.elapsed().as_micros() as u64;
    tracing::debug!(
        heap_bytes,
        mapped_bytes,
        took_us,
        "nobody is using Icebreak: gave memory back"
    );
}

/// Waits while someone is using the app, and says whether anyone was.
pub(crate) fn waited_for_use() -> bool {
    let current = current();
    let waited = current.now;
    drop(
        CHANGED
            .wait_while(current, |current| current.now)
            .unwrap_or_else(PoisonError::into_inner),
    );
    waited
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_waits_while_someone_is_using_the_app() {
        assert!(!waited_for_use());
        in_use(true);
        let waiting = std::thread::spawn(waited_for_use);
        std::thread::sleep(Duration::from_millis(50));
        in_use(true);
        assert!(!waiting.is_finished());
        in_use(false);
        assert!(waiting.join().unwrap());
        assert!(!waited_for_use());

        // Someone who comes back in time, even to leave again, keeps it all.
        let turn = current().turn;
        assert!(stays_unused(turn, Duration::from_millis(10)));
        let resting = std::thread::spawn(move || stays_unused(turn, Duration::from_secs(60)));
        std::thread::sleep(Duration::from_millis(50));
        in_use(true);
        in_use(false);
        assert!(!resting.join().unwrap());
        in_use(true);
    }
}
