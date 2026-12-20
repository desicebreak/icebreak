use std::collections::VecDeque;

use super::BLOCK;

/// The gate opens on a block the suppressor takes for speech that's louder
/// than the sensitivity, in RMS dBFS after processing, or on any block this
/// many dB louder still, once [`OPEN_AFTER`] such blocks come in a row.
pub(super) const NOT_SPEECH: f32 = 18.0;
/// What's left of a click comes out of DeepFilterNet louder than the
/// sensitivity, over two blocks since its frames overlap, and its speech
/// estimate takes it for speech: one such block opened the gate on 7 of 33
/// mouse clicks, two on 4. While open, one block holds it.
pub(super) const OPEN_AFTER: u32 = 3;
/// It stays open this many 10 ms blocks after the last that would open it.
pub(super) const GATE_HOLD: u32 = 40;
/// Blocks kept from before the gate opens and sent when it does: a word's
/// quiet start, such as an "h", comes before it's loud or clear enough to open
/// it. Speech goes out this much later while the gate stays open.
pub const BEFORE_OPENING: usize = 10;
/// The suppressor takes a few blocks to learn the noise, which passes
/// meanwhile, so the gate stays shut for this many after the microphone opens.
pub(super) const WARM_UP: u32 = 20;

/// Sends the microphone only while someone talks, starting a little before.
pub struct Gate {
    /// The quietest speech it opens on, in RMS dBFS.
    pub(super) sensitivity: f32,
    pub(super) hold: u32,
    pub(super) heard: u32,
    /// How many blocks in a row would have opened it.
    pub(super) opening: u32,
    /// The last blocks while shut, oldest first.
    pub(super) before: VecDeque<[f32; BLOCK]>,
    /// What the last block sends.
    pub(super) sent: Vec<[f32; BLOCK]>,
}

impl Default for Gate {
    fn default() -> Self {
        Self {
            sensitivity: crate::noise::DEFAULT_SENSITIVITY,
            hold: 0,
            heard: 0,
            opening: 0,
            before: VecDeque::with_capacity(BEFORE_OPENING),
            sent: Vec::with_capacity(BEFORE_OPENING + 1),
        }
    }
}

impl Gate {
    pub fn is_open(&self) -> bool {
        self.hold > 0
    }

    /// Takes the next 10 ms block, with its level and whether the suppressor
    /// takes it for speech, and returns the blocks to send: none while closed,
    /// and on opening, those kept from before too.
    pub(super) fn block(
        &mut self,
        samples: &[f32; BLOCK],
        level: f32,
        speech: bool,
    ) -> &[[f32; BLOCK]] {
        let was_open = self.is_open();
        self.heard = self.heard.saturating_add(1);
        let warm = self.heard > WARM_UP;
        let floor = if speech {
            self.sensitivity
        } else {
            self.sensitivity + NOT_SPEECH
        };
        self.opening = if warm && level > floor {
            self.opening.saturating_add(1)
        } else {
            0
        };
        if self.opening >= OPEN_AFTER || (self.opening > 0 && was_open) {
            self.hold = GATE_HOLD;
        } else {
            self.hold = self.hold.saturating_sub(1);
        }
        self.sent.clear();
        if !self.is_open() {
            if self.before.len() == BEFORE_OPENING {
                self.before.pop_front();
            }
            self.before.push_back(*samples);
            return &self.sent;
        }
        if !was_open {
            self.sent.extend(self.before.drain(..));
        }
        self.sent.push(*samples);
        &self.sent
    }

    /// Takes the next block in push-to-talk, which sends it while `open`
    /// rather than when it hears speech, as Discord's does.
    pub(super) fn pass(&mut self, samples: &[f32; BLOCK], open: bool) -> &[[f32; BLOCK]] {
        self.heard = self.heard.saturating_add(1);
        self.opening = 0;
        // Back in voice activation, the next block decides.
        self.hold = u32::from(open);
        self.before.clear();
        self.sent.clear();
        if open {
            self.sent.push(*samples);
        }
        &self.sent
    }
}
