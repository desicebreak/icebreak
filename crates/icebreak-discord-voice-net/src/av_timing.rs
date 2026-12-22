//! Where a watched stream's sound and picture sit on the streamer's own clock.
//!
//! A picture's RTP timestamp counts 90 kHz ticks and a sound's 48 kHz samples,
//! each from a start of its own, so the two only compare once an RTCP sender
//! report on each SSRC has said what its clock read at a wall-clock (NTP)
//! time. The sound a viewer hears leads: the player says which of its samples
//! is audible when ([`StreamClocks::heard`]), and a picture the sound has
//! passed by more than [`LATE`] isn't worth showing ([`LatePictures`]). A
//! picture is never held back for the sound.
//!
//! Everything here is a function of the instants it's given, so a test drives
//! it without waiting.

use std::{
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use crate::rtp::SenderReport;

/// What a stream's picture timestamps count, a second.
const PICTURE_RATE: i64 = 90_000;
/// What its sound timestamps count, a second.
const SOUND_RATE: i64 = 48_000;
/// A sender report older than this says nothing about the stream now: one
/// comes about every second.
pub const STALE: Duration = Duration::from_secs(5);
/// Once the player has said nothing for this long, no sound is audible: it
/// says so every 20 ms while it plays the stream's.
pub const SILENT: Duration = Duration::from_millis(250);
/// A picture the audible sound has passed by more than this is dropped.
pub const LATE: Duration = Duration::from_millis(80);
/// The longest a run of late pictures is dropped for. Skipping is for a clump
/// that came through at once, after a lost packet; pictures still late after
/// this are how the stream arrives, and dropping them would freeze it.
pub const SKIPS_AT_MOST: Duration = Duration::from_secs(1);
/// Sound and picture further apart than this aren't lag: a clock began again
/// since its last report, and the skew is unknown until the next one.
const IMPLAUSIBLE: i64 = 10_000_000;
/// The SSRCs whose reports are kept: a stream has two that report, and new
/// ones when its sender starts again.
const KEPT: usize = 4;

/// What one SSRC's clock read at a wall-clock time, and when that was said.
#[derive(Clone, Copy)]
struct Report {
    report: SenderReport,
    came: Instant,
}

/// The sound the player put out last: `rtp` on `ssrc` is audible at `at`.
#[derive(Clone, Copy)]
struct Heard {
    ssrc: u32,
    rtp: u32,
    at: Instant,
}

#[derive(Default)]
struct State {
    reports: [Option<Report>; KEPT],
    heard: Option<Heard>,
}

/// A watched stream's clocks: the connection writes the sender reports, the
/// sound's player what's audible, and whoever shows the pictures asks how far
/// each is from the sound. Reports are kept by SSRC, so a sender that changes
/// SSRC is unknown until the new one reports, never measured against the old
/// one's clock.
#[derive(Default)]
pub struct StreamClocks {
    state: Mutex<State>,
}

impl StreamClocks {
    /// A sender report that came at `now`.
    pub fn report(&self, report: SenderReport, now: Instant) {
        let mut state = self.lock();
        let slot = state
            .reports
            .iter()
            .position(|kept| kept.is_some_and(|kept| kept.report.ssrc == report.ssrc))
            .or_else(|| state.reports.iter().position(Option::is_none))
            .unwrap_or_else(|| {
                // The one heard from longest ago makes room.
                (0..KEPT)
                    .min_by_key(|&slot| state.reports[slot].map(|kept| kept.came))
                    .unwrap_or_default()
            });
        state.reports[slot] = Some(Report { report, came: now });
    }

    /// The sound with timestamp `rtp` on `ssrc` is audible at `at`, which is
    /// usually a little ahead: what's still queued for the speakers.
    pub fn heard(&self, ssrc: u32, rtp: u32, at: Instant) {
        self.lock().heard = Some(Heard { ssrc, rtp, at });
    }

    /// How far the picture stamped `rtp` on `ssrc` is from the sound audible
    /// at `now`, in microseconds: positive is a picture ahead of the sound,
    /// negative one the sound has passed. `None` while that can't be known:
    /// no sound audible, a sender report missing or [`STALE`], or clocks
    /// that don't relate.
    pub fn skew(&self, ssrc: u32, rtp: u32, now: Instant) -> Option<i64> {
        let state = self.lock();
        let heard = state.heard?;
        if now.saturating_duration_since(heard.at) > SILENT {
            return None;
        }
        let fresh = |ssrc| {
            state
                .reports
                .iter()
                .flatten()
                .find(|kept| kept.report.ssrc == ssrc)
                .filter(|kept| now.saturating_duration_since(kept.came) < STALE)
                .map(|kept| kept.report)
        };
        let (picture, sound) = (fresh(ssrc)?, fresh(heard.ssrc)?);
        // Each timestamp's distance from its own report, read signed so that
        // one past the wrap is a small step.
        let ticks = |rtp: u32, from: u32, rate: i64| {
            i64::from(rtp.wrapping_sub(from) as i32) * 1_000_000 / rate
        };
        // From the sample that's audible at `heard.at` to the one at `now`.
        let since = match now.checked_duration_since(heard.at) {
            Some(after) => after.as_micros() as i64,
            None => -(heard.at.duration_since(now).as_micros() as i64),
        };
        let sound_at = ticks(heard.rtp, sound.rtp, SOUND_RATE) + since;
        let picture_at = ticks(rtp, picture.rtp, PICTURE_RATE);
        // NTP time in 32.32 fixed point: the difference, wrapping, is right
        // across its turn as well.
        let reports = i128::from(picture.ntp.wrapping_sub(sound.ntp) as i64);
        let reports = ((reports * 1_000_000) >> 32) as i64;
        let skew = reports.saturating_add(picture_at).saturating_sub(sound_at);
        (skew.unsigned_abs() <= IMPLAUSIBLE.unsigned_abs()).then_some(skew)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Which late pictures to drop.
#[derive(Default)]
pub struct LatePictures {
    /// When the run of late pictures going on began.
    since: Option<Instant>,
}

impl LatePictures {
    /// Whether to drop the picture that is `skew` from the sound at `now`
    /// ([`StreamClocks::skew`]): one more than [`LATE`] behind it, unless
    /// every one has been for [`SKIPS_AT_MOST`]. An unknown skew drops
    /// nothing.
    pub fn drops(&mut self, skew: Option<i64>, now: Instant) -> bool {
        if skew.is_none_or(|skew| skew >= -(LATE.as_micros() as i64)) {
            self.since = None;
            return false;
        }
        let since = *self.since.get_or_insert(now);
        now.saturating_duration_since(since) < SKIPS_AT_MOST
    }
}

#[cfg(test)]
mod tests;
