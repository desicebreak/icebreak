//! The bytes between a caller's thread, which blocks, and a device's
//! callback, which must not. A fixed ring, allocated once when the stream
//! opens, so memory stays as flat as the stream is long.

use std::{
    sync::{Condvar, Mutex, MutexGuard},
    time::Duration,
};

use anyhow::{Result, anyhow, bail};

use super::super::Format;

/// How long a caller waits on a device that gives no sign before the stream
/// counts as stalled, so [`super::super::LastingOutput`] opens it again.
const STALLED: Duration = Duration::from_secs(4);

pub struct Queue {
    format: Format,
    state: Mutex<State>,
    changed: Condvar,
}

struct State {
    ring: Box<[u8]>,
    /// Where the oldest byte is.
    head: usize,
    len: usize,
    /// The most that may wait to play, of what the ring has room for.
    keep: usize,
    /// How long after the callback what it takes is heard.
    latency: Duration,
    /// Why the device's stream ended.
    failed: Option<String>,
    /// Callers currently blocked in [`Queue::wait`].
    waiters: usize,
}

impl Queue {
    pub fn new(format: Format, capacity: Duration) -> Self {
        // Whole frames, and room for at least a couple.
        let frames = format.bytes(capacity) / format.frame_bytes();
        let bytes = frames.max(2) * format.frame_bytes();
        Self {
            format,
            state: Mutex::new(State {
                ring: vec![0; bytes].into(),
                head: 0,
                len: 0,
                keep: bytes,
                latency: Duration::ZERO,
                failed: None,
                waiters: 0,
            }),
            changed: Condvar::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Waits for a change, and says why when the stream has ended or has
    /// given no sign for [`STALLED`].
    fn wait<'a>(&self, mut state: MutexGuard<'a, State>) -> Result<MutexGuard<'a, State>> {
        state.waiters += 1;
        let (mut state, timeout) = self
            .changed
            .wait_timeout(state, STALLED)
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state.waiters -= 1;
        if let Some(why) = &state.failed {
            bail!("{why}");
        }
        if timeout.timed_out() {
            bail!("the device stopped taking sound");
        }
        Ok(state)
    }

    /// The device's stream ended: every caller waiting gives up.
    pub fn fail(&self, why: String) {
        let notify = {
            let mut state = self.lock();
            state.failed.get_or_insert(why);
            state.waiters > 0
        };
        if notify {
            self.changed.notify_all();
        }
    }

    // The caller's side of playback.

    /// Keeps `queue` waiting to play from here on, up to the capacity: a
    /// shorter one plays down to it.
    pub fn keep(&self, queue: Duration) {
        let frames = self.format.bytes(queue) / self.format.frame_bytes();
        let mut state = self.lock();
        state.keep = (frames.max(2) * self.format.frame_bytes()).min(state.ring.len());
        let notify = state.waiters > 0;
        drop(state);
        if notify {
            self.changed.notify_all();
        }
    }

    /// Queues `bytes`, waiting while the queue is full.
    pub fn write(&self, mut bytes: &[u8]) -> Result<()> {
        let mut state = self.lock();
        while !bytes.is_empty() {
            if let Some(why) = &state.failed {
                bail!("{why}");
            }
            let room = state.keep.saturating_sub(state.len);
            if room == 0 {
                state = self.wait(state)?;
                continue;
            }
            let (now, later) = bytes.split_at(room.min(bytes.len()));
            state.push(now);
            bytes = later;
        }
        Ok(())
    }

    /// Waits until the device has taken everything, and then until it has
    /// played it.
    pub fn drain(&self) -> Result<()> {
        let mut state = self.lock();
        while state.len > 0 {
            state = self.wait(state)?;
        }
        let latency = state.latency;
        drop(state);
        std::thread::sleep(latency);
        Ok(())
    }

    pub fn flush(&self) {
        let mut state = self.lock();
        state.head = 0;
        state.len = 0;
        let notify = state.waiters > 0;
        drop(state);
        if notify {
            self.changed.notify_all();
        }
    }

    /// How long until what's queued now is heard.
    pub fn latency(&self) -> Duration {
        let state = self.lock();
        let frames = state.len / self.format.frame_bytes();
        Duration::from_secs_f64(frames as f64 / f64::from(self.format.rate.max(1))) + state.latency
    }

    // The device's side of playback.

    /// Fills `out` from the ring, and with silence past what's queued.
    pub fn take(&self, out: &mut [u8], latency: Duration) {
        let mut state = self.lock();
        state.latency = latency;
        let taken = state.pop(out);
        let notify = state.waiters > 0;
        drop(state);
        out[taken..].fill(0);
        if notify {
            self.changed.notify_all();
        }
    }

    // The device's side of recording.

    /// Keeps what the microphone heard; when callers fall behind, the oldest
    /// is dropped, so a stall is never heard late.
    pub fn give(&self, mut bytes: &[u8]) {
        let mut state = self.lock();
        let capacity = state.ring.len();
        if bytes.len() > capacity {
            bytes = &bytes[bytes.len() - capacity..];
        }
        let over = (state.len + bytes.len()).saturating_sub(capacity);
        state.head = (state.head + over) % capacity;
        state.len -= over;
        state.push(bytes);
        let notify = state.waiters > 0;
        drop(state);
        if notify {
            self.changed.notify_all();
        }
    }

    // The caller's side of recording.

    /// Fills `out` with what the microphone hears next, waiting for it.
    pub fn read(&self, out: &mut [u8]) -> Result<()> {
        let mut filled = 0;
        let mut state = self.lock();
        while filled < out.len() {
            filled += state.pop(&mut out[filled..]);
            if filled < out.len() {
                if let Some(why) = &state.failed {
                    return Err(anyhow!("{why}"));
                }
                state = self.wait(state)?;
            }
        }
        Ok(())
    }
}

impl State {
    /// Copies `bytes`, of which the ring has room for all, to its end.
    fn push(&mut self, bytes: &[u8]) {
        let capacity = self.ring.len();
        let end = (self.head + self.len) % capacity;
        let first = bytes.len().min(capacity - end);
        self.ring[end..end + first].copy_from_slice(&bytes[..first]);
        self.ring[..bytes.len() - first].copy_from_slice(&bytes[first..]);
        self.len += bytes.len();
    }

    /// Moves what's oldest to `out`, as much as fits, and says how much.
    fn pop(&mut self, out: &mut [u8]) -> usize {
        let capacity = self.ring.len();
        let count = out.len().min(self.len);
        let first = count.min(capacity - self.head);
        out[..first].copy_from_slice(&self.ring[self.head..self.head + first]);
        out[first..count].copy_from_slice(&self.ring[..count - first]);
        self.head = (self.head + count) % capacity;
        self.len -= count;
        count
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    const MONO: Format = Format {
        rate: 1000,
        channels: 1,
        float: false,
    };

    #[test]
    fn bytes_come_out_in_order_around_the_ring() {
        // 10 ms of 16-bit mono at 1 kHz: 10 frames of 2 bytes.
        let queue = Queue::new(MONO, Duration::from_millis(10));
        for round in 0u8..5 {
            let bytes: Vec<u8> = (0..14).map(|at| round * 20 + at).collect();
            queue.give(&bytes);
            // The ring held 20 bytes, so all 14 are there.
            let mut out = [0; 14];
            queue.read(&mut out).unwrap();
            assert_eq!(out.to_vec(), bytes);
        }
    }

    #[test]
    fn a_microphone_that_is_not_read_drops_its_oldest() {
        let queue = Queue::new(MONO, Duration::from_millis(10));
        queue.give(&(0..16).collect::<Vec<u8>>());
        queue.give(&(16..32).collect::<Vec<u8>>());
        let mut out = [0; 20];
        queue.read(&mut out).unwrap();
        assert_eq!(out.to_vec(), (12..32).collect::<Vec<u8>>());
    }

    #[test]
    fn playback_waits_for_the_device_and_ends_with_silence() {
        let queue = Arc::new(Queue::new(MONO, Duration::from_millis(10)));
        let device = {
            let queue = queue.clone();
            std::thread::spawn(move || {
                let mut heard = Vec::new();
                while heard.iter().filter(|byte| **byte != 0).count() < 60 {
                    std::thread::sleep(Duration::from_millis(2));
                    let mut out = [0xff; 8];
                    queue.take(&mut out, Duration::from_millis(1));
                    heard.extend_from_slice(&out);
                }
                heard
            })
        };
        // Three times the ring, so writing waits for the device.
        let bytes: Vec<u8> = (1..=60).collect();
        queue.write(&bytes).unwrap();
        queue.drain().unwrap();
        let heard = device.join().unwrap();
        let played: Vec<u8> = heard.iter().copied().filter(|byte| *byte != 0).collect();
        assert_eq!(played, bytes);
    }

    #[test]
    fn a_failed_stream_ends_every_wait() {
        let queue = Arc::new(Queue::new(MONO, Duration::from_millis(10)));
        queue.write(&[1; 20]).unwrap();
        let waiting = {
            let queue = queue.clone();
            std::thread::spawn(move || queue.write(&[1; 4]))
        };
        std::thread::sleep(Duration::from_millis(30));
        queue.fail("unplugged".into());
        let error = waiting.join().unwrap().unwrap_err();
        assert_eq!(error.to_string(), "unplugged");
        assert!(queue.read(&mut [0; 40]).is_err());
    }
}
