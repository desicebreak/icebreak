//! How the playout's waiting adapts to the link. It starts with little and
//! grows by stretching: a turn made up while the playhead stays where it is,
//! as a call's playout does when nothing has come yet, so that what was late
//! still plays and every frame after it has that much longer to arrive. Once
//! calm, frames that keep coming a whole turn early are spent again, one at a
//! time, by the same drift control a call's speakers have; speakers that ran
//! dry are left that much fuller until it's calm.

use icebreak_discord_voice_net::opus::{SPLICE, splice};

use super::*;

/// Turns without a stretch before the waiting shrinks again: 5 s.
pub(crate) const CALM_TURNS: u32 = 250;
/// Turns with a frame to spare before a loud one is cut: 5 s. A quiet one is
/// cut at once.
const LOUD_TURNS: u32 = 250;
/// A frame has to come this much more than a turn early to be spare.
const HEADROOM: Duration = Duration::from_millis(5);

/// The first samples of a skipped frame, which the next one fades in from.
pub(crate) type Fade = [i16; SPLICE * CHANNELS];

impl Playout {
    /// Lets go of what piled up before sound started, or while it had
    /// stopped, past twice what starts it: playing it would only make
    /// everything after it late.
    pub(crate) fn drop_backlog(&mut self) {
        if self.waiting.len() <= START * 2 {
            return;
        }
        let over = self.waiting.len() - START;
        self.waiting.drain(..over);
        self.counts.skipped += over as u64;
    }

    /// Frame `sequence` came after its slot played. If its slot was made up
    /// for want of it, the link is slower than the waiting allows for.
    pub(crate) fn came_late(&mut self, sequence: u16) {
        if self
            .missed
            .is_some_and(|missed| missed.wrapping_sub(sequence) < u16::from(GONE))
            && self.held() < MOST_SAMPLES
        {
            self.behind = true;
            self.steady = 0;
        }
    }

    /// Notes how early the playhead's frame, which came at `arrived`, was for
    /// this turn, and says whether to drop what it decoded to, `samples`
    /// long, for the one after: frames have been coming a whole turn early
    /// for a whole window.
    ///
    /// A window is 50 frames taken, a second of 20 ms ones, and a skip spends
    /// the window's spare, so no more than a turn a second goes unheard — 2 %.
    /// A long packet declines it, since a skip would take more than a turn:
    /// the time bound drops whole frames of those instead, and conceals their
    /// slots.
    pub(crate) fn skips(&mut self, arrived: Instant, samples: usize) -> bool {
        // Without speakers that say when they run out, what waits behind
        // this frame is all there is to go by.
        let spare = match self.deadline {
            Some(deadline) => {
                let early = deadline.saturating_duration_since(arrived);
                let early = early.saturating_sub(HEADROOM + self.keep);
                (early.as_millis() / TURN.as_millis()) as usize
            }
            None => self.waiting.len(),
        };
        self.surplus.note(spare);
        self.steady = self.steady.saturating_add(1);
        self.loud = if spare == 0 { 0 } else { self.loud + 1 };
        // The next packet plays instead: it waits already, or, this one being
        // a turn early, comes before the speakers need it.
        let following = self.next.is_some_and(|next| {
            self.waiting
                .front()
                .map_or(self.deadline.is_some() && spare > 0, |frame| {
                    frame.sequence == next
                })
        });
        // A long packet would skip more than a turn.
        if !following || samples != SAMPLES {
            return false;
        }
        let played = &self.pcm[..samples * CHANNELS];
        let (steady, loud) = (self.steady >= CALM_TURNS, self.loud >= LOUD_TURNS);
        let skips = self
            .surplus
            .skips(|| steady && (loud || power(played) < QUIET));
        if skips {
            self.counts.skipped += 1;
            self.loud = 0;
            let mut fade = [0; SPLICE * CHANNELS];
            fade.copy_from_slice(&self.pcm[..SPLICE * CHANNELS]);
            self.fade = Some(fade);
        }
        skips
    }

    /// Fades the frame just decoded in from the one skipped for it.
    pub(crate) fn fade_in(&mut self, samples: usize) {
        if let Some(fade) = self.fade.take()
            && samples >= SPLICE
        {
            splice(&fade, &mut self.pcm[..samples * CHANNELS], CHANNELS);
        }
    }
}
