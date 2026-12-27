//! The heap that decoding leaves behind. Decoders work in buffers larger than
//! the picture they make, on several threads, and the allocator keeps what they
//! free: tens of megabytes after a start has decoded the pickers' pictures, or
//! after someone has looked through them.

use std::{
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

/// How much has to be decoded for the heap to be worth giving back.
const WORTH: usize = 8 * 1024 * 1024;
/// How long nothing may have been decoded: giving the heap back in the middle
/// would only have it asked for again.
const QUIET: Duration = Duration::from_secs(3);
/// How long those told of the quiet have to let go of what they can.
const LET_GO: Duration = Duration::from_millis(250);

#[derive(Default)]
struct Leftovers {
    /// Bytes decoded since the heap was last given back.
    decoded: usize,
    last: Option<Instant>,
    /// A thread waits for the quiet.
    waiting: bool,
}

impl Leftovers {
    /// Counts `bytes`, and says whether a thread should start waiting.
    fn used(&mut self, bytes: usize, now: Instant) -> bool {
        self.decoded = self.decoded.saturating_add(bytes);
        self.last = Some(now);
        let wait = !self.waiting && self.decoded >= WORTH;
        self.waiting |= wait;
        wait
    }

    /// How much longer to wait, or `None` once it's quiet, which starts the
    /// count again.
    fn left(&mut self, now: Instant) -> Option<Duration> {
        let quiet = self
            .last
            .map_or(QUIET, |last| now.saturating_duration_since(last));
        if quiet < QUIET {
            return Some(QUIET - quiet);
        }
        *self = Self::default();
        None
    }
}

static LEFTOVERS: Mutex<Leftovers> = Mutex::new(Leftovers {
    decoded: 0,
    last: None,
    waiting: false,
});

fn leftovers() -> std::sync::MutexGuard<'static, Leftovers> {
    LEFTOVERS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A `width` by `height` picture was decoded, or unpacked. After enough of them, and once no
/// more come, the free heap goes back to the system, on a thread of its own.
pub fn used(width: u32, height: u32) {
    let bytes = width as usize * height as usize * 4;
    if !leftovers().used(bytes, Instant::now()) {
        return;
    }
    let wait = || {
        loop {
            let left = leftovers().left(Instant::now());
            match left {
                Some(left) => std::thread::sleep(left),
                None => break,
            }
        }
        let listeners = crate::state().quiet.clone();
        for tell in &listeners {
            tell();
        }
        std::thread::sleep(LET_GO);
        let started = Instant::now();
        let heap_bytes = crate::heap::release();
        let took_us = started.elapsed().as_micros() as u64;
        tracing::info!(heap_bytes, took_us, "gave back what decoding left");
    };
    if let Err(error) = std::thread::Builder::new()
        .name("icebreak-memory".to_owned())
        .spawn(wait)
    {
        tracing::warn!(%error, "the free heap stays");
        leftovers().waiting = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_heap_goes_back_once_after_enough_was_decoded_and_its_quiet() {
        let start = Instant::now();
        let after = |ms| start + Duration::from_millis(ms);
        let mut leftovers = Leftovers::default();
        assert!(!leftovers.used(WORTH / 2, start));
        assert!(leftovers.used(WORTH / 2, after(100)));
        // One thread waits, and waits longer as more is decoded.
        assert!(!leftovers.used(WORTH, after(2_000)));
        assert_eq!(
            leftovers.left(after(3_100)),
            Some(Duration::from_millis(1_900))
        );
        assert_eq!(leftovers.left(after(5_000)), None);
        assert!(!leftovers.used(WORTH / 2, after(6_000)));
    }
}
