//! A watched stream's frames as they wait to be decoded, with a look at
//! whether another is behind the one just taken.

use std::{cell::RefCell, sync::mpsc, time::Duration};

pub(super) struct Frames<T> {
    waiting: mpsc::Receiver<T>,
    /// The frame a look found, which [`Frames::next`] gives out first.
    found: RefCell<Option<T>>,
}

impl<T> Frames<T> {
    pub(super) fn new(waiting: mpsc::Receiver<T>) -> Self {
        Self {
            waiting,
            found: RefCell::new(None),
        }
    }

    /// The next frame, waiting at most `wait`.
    pub(super) fn next(&self, wait: Duration) -> Option<T> {
        self.found
            .take()
            .or_else(|| self.waiting.recv_timeout(wait).ok())
    }

    /// Whether [`Self::next`] has a frame at once.
    pub(super) fn more(&self) -> bool {
        let mut found = self.found.borrow_mut();
        if found.is_none() {
            *found = self.waiting.try_recv().ok();
        }
        found.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_ahead_keeps_the_frames_and_their_order() {
        let (sender, waiting) = mpsc::channel();
        let frames = Frames::new(waiting);
        assert!(!frames.more());
        sender.send(1).unwrap();
        sender.send(2).unwrap();
        assert!(frames.more());
        assert!(frames.more(), "looking twice takes nothing");
        assert_eq!(frames.next(Duration::ZERO), Some(1));
        assert!(frames.more());
        assert_eq!(frames.next(Duration::ZERO), Some(2));
        assert!(!frames.more(), "the last one has none behind it");
        assert_eq!(frames.next(Duration::ZERO), None);
    }
}
