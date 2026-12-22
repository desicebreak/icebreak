//! The playout: a stream's frames put in order, held for the late ones and
//! concealed where a packet is missing.

use super::*;

impl Playout {
    pub(crate) fn new() -> Result<Self> {
        Ok(Self {
            decoder: opus::Decoder::new(CHANNELS as u16)?,
            waiting: VecDeque::with_capacity(MOST + 1),
            next: None,
            expected: None,
            left: 0..0,
            pcm: vec![0; RATE as usize / 1000 * 120 * CHANNELS],
            ssrc: None,
            prime: None,
            hold: None,
            missing: 0,
            packet: 0,
            dropped: None,
            surplus: Surplus::default(),
            clocks: None,
            counts: Counts::default(),
        })
    }

    /// Tells the stream's clocks that the last turn written is heard
    /// `latency` from now: its timestamp is where the next turn begins.
    pub(crate) fn tell(&self, latency: impl FnOnce() -> Option<Duration>) {
        let (Some(clocks), Some(ssrc), Some(expected)) = (&self.clocks, self.ssrc, self.expected)
        else {
            return;
        };
        // What's left of a long packet hasn't been written yet.
        let end = expected.wrapping_sub((self.left.len() / CHANNELS) as u32);
        if let Some(latency) = latency() {
            clocks.heard(ssrc, end, Instant::now() + latency);
        }
    }

    /// Queues a frame that came at `now`.
    pub(crate) fn push(&mut self, frame: ReceivedSound, now: Instant) -> Landing {
        self.counts.came += 1;
        // Another SSRC is another stream, or the sender starting again: its
        // sequence numbers say nothing about the old ones', so this comes
        // before any comparison below.
        if self.ssrc.is_some_and(|ssrc| ssrc != frame.ssrc) {
            self.restart(frame, now);
            return Landing::Restart;
        }
        self.ssrc = Some(frame.ssrc);
        // A timestamp a second from where the last played one left the
        // stream is a sender that began again. One that wrapped is not: read
        // signed, its difference is small.
        if let Some(expected) = self.expected {
            let jump = frame.timestamp.wrapping_sub(expected) as i32;
            if jump.unsigned_abs() > JUMP.unsigned_abs() {
                self.restart(frame, now);
                return Landing::Restart;
            }
        }
        // It waited in the queue through a stall: playing it now would only
        // add to the delay.
        if now.saturating_duration_since(frame.arrived) > STALE {
            if self.next.is_some() {
                // A stalled player starts again rather than concealing the
                // gap it fell behind by.
                self.reset();
            }
            self.counts.late += 1;
            return Landing::Late;
        }
        // Its slot played already: it can never play now. One for the slot
        // the playhead is missing is the packet the hold is waiting for, so
        // it's queued.
        if self.next.is_some_and(|next| before(frame.sequence, next)) {
            self.counts.late += 1;
            return Landing::Late;
        }
        self.queue(frame, now)
    }

    /// Starts the playout again with `frame`: a new SSRC, or a timestamp that
    /// began again, leaves nothing waiting that could still play.
    pub(crate) fn restart(&mut self, frame: ReceivedSound, now: Instant) {
        self.reset();
        self.ssrc = Some(frame.ssrc);
        self.counts.restarts += 1;
        self.queue(frame, now);
    }

    /// Inserts a frame in sequence order, then lets go of what's over a bound.
    pub(crate) fn queue(&mut self, frame: ReceivedSound, now: Instant) -> Landing {
        let at = self
            .waiting
            .iter()
            .rposition(|waiting| !before(frame.sequence, waiting.sequence))
            .map_or(0, |at| at + 1);
        if at > 0 && self.waiting[at - 1].sequence == frame.sequence {
            self.counts.duplicate += 1;
            return Landing::Duplicate;
        }
        let landing = if at == self.waiting.len() {
            Landing::InOrder
        } else {
            Landing::Reordered
        };
        self.waiting.insert(at, frame);
        if self.next.is_none() {
            // A (re)start: the first frame begins the wait to play.
            self.prime.get_or_insert(now);
        }
        // Two bounds, because one is about memory and the other about delay:
        // frames for the room they take, sound for the time it takes to play.
        // A 20 ms stream meets both at the same depth; a music bot's packets
        // meet the second far sooner, which is what keeps its delay from
        // being three times as long.
        while self.waiting.len() > MOST && self.discharge() {}
        while self.held() > MOST_SAMPLES && self.discharge() {}
        landing
    }

    /// The sound waiting, in samples per channel: from where the next turn's
    /// sound begins to the end of the newest frame. Timestamps say where
    /// frames belong, so a packet that plays over three turns is counted as
    /// the three turns it takes, and the rest of one playing now is already
    /// in `expected`.
    pub(crate) fn held(&self) -> u32 {
        let (Some(front), Some(back)) = (self.waiting.front(), self.waiting.back()) else {
            return 0;
        };
        let from = match (self.next, self.expected) {
            // Playing: what's held comes after the sound already accounted
            // for, this turn's and the next turns' of a long packet.
            (Some(_), Some(expected)) => expected,
            // Not playing: nothing has played, so every frame that waits is
            // held.
            _ => front.timestamp,
        };
        // What the last decode made says how long a frame plays. Before
        // anything has decoded, the queue's own spacing does: a stream's
        // packets are as long as the one before them.
        let length = match self.packet {
            0 => self
                .waiting
                .iter()
                .rev()
                .nth(1)
                .map_or(0, |before| back.timestamp.wrapping_sub(before.timestamp)),
            packet => packet,
        };
        let held = back.timestamp.wrapping_add(length).wrapping_sub(from) as i32;
        held.max(0) as u32
    }

    /// Drops one frame from the end the queue is too long at, and says
    /// whether it could. While sound plays, the newest goes: what the sound
    /// waits through is the slots after the playhead's own, and a hole
    /// further in costs the turn its frame would have taken, so dropping a
    /// frame there shortens nothing — while the playhead's own packet going
    /// is the jump cut this is here to avoid. Before it starts, the oldest
    /// go instead: everything waiting will play, and the newest is what came
    /// closest to now.
    pub(crate) fn discharge(&mut self) -> bool {
        let at = if self.next.is_some() {
            match self.waiting.len() {
                0 => return false,
                // Alone, the playhead's own packet is what plays next, and
                // dropping it is the jump cut this is here to avoid.
                1 if self.next == self.waiting.front().map(|front| front.sequence) => return false,
                // The newest goes, including the single frame that came too
                // early for a playhead still missing its own.
                _ => self.waiting.len() - 1,
            }
        } else {
            // Nothing has played: the oldest goes, since everything waiting
            // will play and the newest is what came closest to now.
            if self.waiting.is_empty() {
                return false;
            }
            0
        };
        let Some(gone) = self.waiting.remove(at) else {
            return false;
        };
        self.counts.trimmed += 1;
        if self.next.is_some_and(|next| before(next, gone.sequence)) {
            // Widen the stretch of dropped sequence numbers: the playhead
            // would wait [`LATE`] for a hole a bound made itself, and their
            // slots are the queue's trimming rather than the sender's loss.
            self.dropped = Some(match self.dropped {
                Some((first, last)) if before(gone.sequence, first) => (gone.sequence, last),
                Some((first, last)) if before(last, gone.sequence) => (first, gone.sequence),
                // A burst drops the newest in order, which a stretch already
                // covers; one inside it changes nothing.
                Some(stretch) => stretch,
                None => (gone.sequence, gone.sequence),
            });
        }
        true
    }

    /// Whether the playhead's missing packet, `sequence`, is one a bound
    /// emptied rather than one the sender lost: the queue's own doing, not
    /// the link's. Forgets a stretch once the playhead has played past it, so
    /// a run of loss can't hide behind an old trim.
    pub(crate) fn trimmed(&mut self, sequence: u16) -> bool {
        let Some((first, last)) = self.dropped else {
            return false;
        };
        if before(last, sequence) {
            self.dropped = None;
            return false;
        }
        !before(sequence, first)
    }

    /// The next 20 ms into `self.pcm`, or how long to wait for something to
    /// play.
    pub(crate) fn next(&mut self, now: Instant) -> Turn {
        // A packet longer than 20 ms, as music bots send, plays over as many
        // turns as it takes.
        if !self.left.is_empty() {
            return self.turn(Played::Frame);
        }
        if self.next.is_none() {
            // Not playing: starts once a few frames wait, or one has waited
            // long enough that nothing more is coming.
            let primed = self.waiting.len() >= START
                || self
                    .prime
                    .is_some_and(|prime| now.saturating_duration_since(prime) >= PRIME);
            let Some(front) = self.waiting.front().filter(|_| primed) else {
                return Turn::Wait(self.wait_for(now));
            };
            self.next = Some(front.sequence);
            self.prime = None;
        }
        let mut next = self.next.expect("playing");
        loop {
            // Packets whose slot played already can never play: they came too
            // late to be worth the delay of waiting for them.
            while self
                .waiting
                .front()
                .is_some_and(|frame| before(frame.sequence, next))
            {
                self.waiting.pop_front();
                self.counts.late += 1;
            }
            if self
                .waiting
                .front()
                .is_some_and(|frame| frame.sequence == next)
            {
                if let Some(turn) = self.play(next) {
                    return turn;
                }
                // The drift control took that frame whole, and no turn is
                // spent on it: the packet after it plays in this turn instead,
                // which is what shortens playback by the interval the sender
                // ran ahead by. Each drop takes a frame out of the queue and
                // puts none back, so this ends with a turn to play.
                next = self.next.expect("still playing");
                continue;
            }
            return if self.waiting.is_empty() {
                self.play_nothing(next)
            } else {
                self.play_missing(next, now)
            };
        }
    }

    /// Plays the playhead's packet, `next`: `None` when the drift control
    /// dropped it whole, so that the packet after it plays in this turn.
    pub(crate) fn play(&mut self, next: u16) -> Option<Turn> {
        let frame = self.waiting.pop_front().expect("the playhead");
        self.missing = 0;
        self.hold = None;
        self.next = Some(next.wrapping_add(1));
        let samples = match self.decoder.decode(&frame.opus, &mut self.pcm, false) {
            Ok(samples) => samples,
            Err(error) => {
                tracing::debug!(
                    %error,
                    sequence = frame.sequence,
                    length = frame.opus.len(),
                    "a stream sound frame didn't decode"
                );
                self.packet = SAMPLES as u32;
                self.expected = Some(frame.timestamp.wrapping_add(SAMPLES as u32));
                return Some(self.conceal(Missing::Broken));
            }
        };
        self.expected = Some(frame.timestamp.wrapping_add(samples as u32));
        if samples == 0 {
            return Some(self.conceal(Missing::Broken));
        }
        // How long this one plays, which the next queue bound counts.
        self.packet = samples as u32;
        self.counts.played += 1;
        self.set_left(samples);
        if self.skips(samples) {
            // The queue had frames to spare, so this one goes unheard: that is
            // what keeps the delay from growing. Nothing is left of it to
            // play, rather than a turn of silence in its place, which would
            // spend the very interval the skip is here to save and leave the
            // delay where it was.
            self.left = 0..0;
            return None;
        }
        Some(self.turn(Played::Frame))
    }

    /// The playhead's packet is missing, and nothing waits after it.
    pub(crate) fn play_nothing(&mut self, next: u16) -> Turn {
        self.hold = None;
        let trimmed = self.trimmed(next);
        self.missing = self.missing.saturating_add(1);
        self.next = Some(next.wrapping_add(1));
        self.expected = self
            .expected
            .map(|expected| expected.wrapping_add(SAMPLES as u32));
        if self.missing >= GONE {
            // The sender stopped, rather than a packet coming late: silence
            // while waiting for it to start again, not made-up sound for
            // ever. A stretch of slots the queue's own bound emptied ends the
            // same way, which is how a playhead far behind a fast sender gets
            // back to the sound that's here instead of chasing what it
            // dropped.
            self.next = None;
            self.missing = 0;
            self.surplus = Surplus::default();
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
    /// [`LATE`], then makes up its 20 ms, and plays that one when its own
    /// turn comes.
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
            if waited < LATE {
                return Turn::Wait(LATE.saturating_sub(waited));
            }
        }
        self.hold = None;
        self.missing = self.missing.saturating_add(1);
        self.next = Some(next.wrapping_add(1));
        self.expected = self
            .expected
            .map(|expected| expected.wrapping_add(SAMPLES as u32));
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

    /// Counts a turn the playhead filled without the packet it wanted,
    /// `missing` saying why.
    pub(crate) fn note(&mut self, missing: Missing) {
        match missing {
            Missing::Lost => self.counts.lost += 1,
            Missing::Starved => self.counts.starved += 1,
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

    /// How long to wait for sound: until the first frame has waited
    /// [`PRIME`], so one that came alone still plays.
    pub(crate) fn wait_for(&self, now: Instant) -> Duration {
        match self.prime {
            Some(prime) => PRIME.saturating_sub(now.saturating_duration_since(prime)),
            None => PRIME,
        }
    }

    /// Counts what waits after the playhead's packet was taken, and says
    /// whether to drop the frame it decoded to, `samples` long, for the one
    /// after: the queue had frames to spare for a whole window.
    ///
    /// This is the drift control there is: a window is 50 frames taken, a
    /// second of 20 ms ones, and a skip spends the window's spare, so no more
    /// than a turn a second goes unheard — 2 % — and only while the queue
    /// keeps frames waiting. A long packet declines it, since a skip would
    /// take more than a turn: the time bound drops whole frames of those
    /// instead, and conceals their slots.
    pub(crate) fn skips(&mut self, samples: usize) -> bool {
        self.surplus.note(self.waiting.len());
        let following = self.next.is_some_and(|next| {
            self.waiting
                .front()
                .is_some_and(|frame| frame.sequence == next)
        });
        // A long packet would skip more than a turn.
        if !following || samples != SAMPLES {
            return false;
        }
        let played = &self.pcm[..samples * CHANNELS];
        let power = played
            .iter()
            .map(|sample| (f32::from(*sample) / 32768.0).powi(2))
            .sum::<f32>()
            / played.len() as f32;
        let skips = self.surplus.skips(|| power < QUIET);
        if skips {
            self.counts.skipped += 1;
        }
        skips
    }

    /// Forgets what waited: deafened, or a stalled player starting again.
    pub(crate) fn reset(&mut self) {
        self.waiting.clear();
        self.next = None;
        self.expected = None;
        self.left = 0..0;
        self.ssrc = None;
        self.prime = None;
        self.hold = None;
        self.missing = 0;
        self.packet = 0;
        self.dropped = None;
        self.surplus = Surplus::default();
    }
}
