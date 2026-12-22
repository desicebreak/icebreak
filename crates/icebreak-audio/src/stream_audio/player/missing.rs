//! What plays when the playhead's packet isn't there.

use super::*;

impl Playout {
    /// The playhead's packet, `next`, is missing, and nothing waits after it.
    /// While the speakers still hold sound it's waited for; then a turn is
    /// stretched over it, and the playhead stays, so it plays once it comes.
    pub(crate) fn play_nothing(&mut self, next: u16, now: Instant) -> Turn {
        self.hold = None;
        let trimmed = self.trimmed(next);
        if !trimmed && let Some(left) = self.time_left(now) {
            return Turn::Wait(left);
        }
        self.missing = self.missing.saturating_add(1);
        // A bound dropped it, so it can never come: its slot passes.
        if trimmed {
            self.pass(next);
        }
        if self.missing >= GONE {
            // The sender stopped, rather than a packet coming late: silence
            // while waiting for it to start again, not made-up sound for
            // ever. A stretch of slots the queue's own bound emptied ends the
            // same way, which is how a playhead far behind a fast sender gets
            // back to the sound that's here instead of chasing what it
            // dropped.
            self.next = None;
            self.missing = 0;
            self.surplus = Surplus::with_cushion(0);
            self.dropped = None;
            return self.silence();
        }
        self.conceal(if trimmed {
            Missing::Trimmed
        } else {
            Missing::Starved
        })
    }

    /// The playhead's packet is missing, and a later one waits: gives it
    /// [`LATE`], or as long as the speakers can spare, then makes up its
    /// 20 ms, and plays that one when its own turn comes.
    pub(crate) fn play_missing(&mut self, next: u16, now: Instant) -> Turn {
        // A bound emptied this slot, so it's gone for certain: it's concealed
        // now rather than waited for.
        let trimmed = self.trimmed(next);
        let missing = if trimmed {
            Missing::Trimmed
        } else {
            Missing::Lost
        };
        // Only the first gap of a run waits: the ones after it are concealed
        // at once, so a burst of loss never waits longer than one packet.
        if self.missing == 0 && !trimmed {
            let hold = *self.hold.get_or_insert(now);
            let waited = now.saturating_duration_since(hold);
            let spared = self.deadline.is_none_or(|deadline| now < deadline);
            if waited < LATE && spared {
                let wait = LATE.saturating_sub(waited);
                return Turn::Wait(self.time_left(now).map_or(wait, |left| wait.min(left)));
            }
        }
        self.hold = None;
        self.missing = self.missing.saturating_add(1);
        self.missed = (!trimmed).then_some(next);
        self.pass(next);
        // The packet after the missing one may carry its forward error
        // correction. A stream's encoder needn't send any, and libopus says
        // nothing that tells them apart, so this is opportunistic: whatever
        // the decode leaves, that packet stays queued and plays as itself on
        // its own turn. When the decode fails, conceal instead.
        let mut recovered = None;
        if let Some(frame) = self.waiting.front()
            && frame.sequence == next.wrapping_add(1)
        {
            recovered = self
                .decoder
                .decode(&frame.opus, &mut self.pcm[..FRAME], true)
                .ok();
        }
        match recovered {
            Some(samples) if samples > 0 => {
                // The next packet's error correction made the sound up, but
                // the packet is still the one that didn't come.
                self.note(missing);
                self.set_left(samples);
                self.turn(Played::Concealed)
            }
            _ => self.conceal(missing),
        }
    }

    /// How long the speakers can still do without a turn.
    fn time_left(&self, now: Instant) -> Option<Duration> {
        let left = self.deadline?.saturating_duration_since(now);
        (!left.is_zero()).then_some(left)
    }

    /// Moves the playhead past `next`'s slot without its packet.
    fn pass(&mut self, next: u16) {
        self.next = Some(next.wrapping_add(1));
        self.expected = self
            .expected
            .map(|expected| expected.wrapping_add(SAMPLES as u32));
    }

    /// Counts a turn the playhead filled without the packet it wanted,
    /// `missing` saying why.
    pub(crate) fn note(&mut self, missing: Missing) {
        match missing {
            Missing::Lost => self.counts.lost += 1,
            Missing::Starved => {
                self.counts.starved += 1;
                self.steady = 0;
            }
            Missing::Behind => self.counts.stretched += 1,
            Missing::Broken => self.counts.broken += 1,
            // The bound counted the frame it dropped, and its slot is what
            // that count is of.
            Missing::Trimmed => {}
        }
    }

    /// 20 ms made up for a packet that didn't play, `missing` saying why.
    pub(crate) fn conceal(&mut self, missing: Missing) -> Turn {
        self.note(missing);
        match self.decoder.conceal(&mut self.pcm[..FRAME]) {
            Ok(samples) if samples > 0 => {
                self.set_left(samples);
                self.turn(Played::Concealed)
            }
            Ok(_) => self.silence(),
            Err(error) => {
                tracing::debug!(%error, "couldn't conceal a stream sound frame");
                self.silence()
            }
        }
    }

    /// 20 ms of silence: nothing can play.
    pub(crate) fn silence(&mut self) -> Turn {
        self.pcm[..FRAME].fill(0);
        self.left = 0..FRAME;
        self.turn(Played::Silence)
    }

    /// Takes the next 20 ms of `pcm`, or what's left of it, to play, and
    /// where in `pcm` it starts.
    pub(crate) fn turn(&mut self, of: Played) -> Turn {
        let start = self.left.start;
        let end = self.left.end.min(start + FRAME).min(self.pcm.len());
        self.left.start = end;
        Turn::Play {
            at: start,
            samples: (end - start) / CHANNELS,
            of,
        }
    }

    /// Limits what plays from `pcm` to the `samples` per channel the decoder
    /// made, clamped to the room `pcm` has.
    pub(crate) fn set_left(&mut self, samples: usize) {
        self.left = 0..samples.min(self.pcm.len() / CHANNELS) * CHANNELS;
    }
}
