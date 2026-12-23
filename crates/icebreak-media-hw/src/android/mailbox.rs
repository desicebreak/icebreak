//! Where a decoder leaves its newest picture for the window, both in one
//! process: a phone runs the stream worker on a thread. A picture the window
//! hasn't taken gives way to a newer one.

use std::{
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use super::HardwareBufferFrame;

/// How long a picture left untaken means nothing shows them, as the shared
/// frames do.
const UNSEEN_AFTER: Duration = Duration::from_millis(250);

struct Waiting {
    picture: Option<HardwareBufferFrame>,
    /// When the oldest picture not taken since was left.
    since: Option<Instant>,
}

struct Shared {
    waiting: Mutex<Waiting>,
    hidden: AtomicBool,
    /// Wakes the window for a picture.
    tell: Box<dyn Fn() + Send + Sync>,
}

/// The decoder's end.
pub struct FrameSender(Arc<Shared>);

/// The window's end.
pub struct FrameReceiver(Arc<Shared>);

/// A connected pair; `tell` is called for each picture left.
pub fn mailbox(tell: impl Fn() + Send + Sync + 'static) -> (FrameSender, FrameReceiver) {
    let shared = Arc::new(Shared {
        waiting: Mutex::new(Waiting {
            picture: None,
            since: None,
        }),
        hidden: AtomicBool::new(false),
        tell: Box::new(tell),
    });
    (FrameSender(shared.clone()), FrameReceiver(shared))
}

impl Shared {
    fn waiting(&self) -> std::sync::MutexGuard<'_, Waiting> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl FrameSender {
    pub fn send(&self, picture: HardwareBufferFrame) {
        let replaced = {
            let mut waiting = self.0.waiting();
            waiting.since.get_or_insert_with(Instant::now);
            waiting.picture.replace(picture)
        };
        // Let go of outside the lock: its hold calls the decoder.
        drop(replaced);
        (self.0.tell)();
    }

    /// Whether the window says nothing shows these pictures.
    pub fn hidden(&self) -> bool {
        self.0.hidden.load(Ordering::Relaxed)
    }

    /// Whether nothing shows the pictures: the window said so, or it left one
    /// untaken for a while.
    pub fn unseen(&self) -> bool {
        self.hidden()
            || self
                .0
                .waiting()
                .since
                .is_some_and(|since| since.elapsed() >= UNSEEN_AFTER)
    }
}

impl FrameReceiver {
    /// The newest picture, if one came since the last call.
    pub fn take(&self) -> Option<HardwareBufferFrame> {
        let mut waiting = self.0.waiting();
        waiting.since = None;
        waiting.picture.take()
    }

    /// Says whether anything shows the pictures, so the decoder can rest.
    pub fn set_hidden(&self, hidden: bool) {
        // Shown again, what was left untaken meanwhile says nothing.
        if self.0.hidden.swap(hidden, Ordering::Relaxed) && !hidden {
            self.0.waiting().since = None;
        }
    }
}

impl std::fmt::Debug for FrameReceiver {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("FrameReceiver")
    }
}
