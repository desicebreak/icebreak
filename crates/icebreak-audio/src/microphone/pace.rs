use std::time::Duration;

/// How long a block of the microphone lasts.
pub(super) const BLOCK_TIME: Duration = Duration::from_millis(10);
/// The microphone has fallen behind once this much waits to be processed:
/// past what a device's larger packets or a thread waking late leave.
pub(super) const BEHIND: Duration = Duration::from_millis(40);

/// Keeps the microphone's processing up with the microphone. Each block
/// should take no longer than the 10 ms it lasts; when a busy machine holds
/// the thread up, audio waits in the microphone's buffer, and once
/// [`BEHIND`] waits, the suppressor runs lightly until it's caught up.
/// Waiting longer, the buffer overflows and the call has nothing to send,
/// which others hear as a robotic voice; a few blocks passed with their
/// noise matter less.
#[derive(Default)]
pub struct Pace {
    /// About how much waits in the microphone's buffer.
    pub(super) waiting: Duration,
    pub(super) behind: bool,
    /// Times it fell behind, blocks run lightly in all, and the most that
    /// waited since it last fell behind, for the log.
    pub(super) times: u32,
    pub(super) light: u32,
    pub(super) most: Duration,
}

impl Pace {
    /// Takes how long a block's read waited and how long its processing
    /// took, and says whether the next block runs lightly. A read that waits
    /// found the buffer empty; one that doesn't took what had waited, and
    /// meanwhile the microphone went on.
    pub fn note(&mut self, read: Duration, took: Duration) -> bool {
        self.waiting = if read >= Duration::from_millis(1) {
            took
        } else {
            (self.waiting + read + took).saturating_sub(BLOCK_TIME)
        };
        if !self.behind && self.waiting >= BEHIND {
            self.behind = true;
            self.times += 1;
            self.most = self.waiting;
            tracing::debug!(
                times = self.times,
                waiting_ms = self.waiting.as_millis() as u64,
                "the microphone fell behind; suppressing noise lightly until it catches up"
            );
        } else if self.behind && self.waiting < BLOCK_TIME {
            self.behind = false;
            tracing::debug!(
                times = self.times,
                light_blocks = self.light,
                most_ms = self.most.as_millis() as u64,
                "the microphone caught up"
            );
        }
        if self.behind {
            self.most = self.most.max(self.waiting);
            self.light += 1;
        }
        self.behind
    }
}
