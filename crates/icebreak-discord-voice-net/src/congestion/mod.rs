//! How fast a Go Live stream sends: a sender-side controller that keeps the
//! uplink's queue short. Discord's client runs libwebrtc's delay-based
//! control on transport-wide feedback; Icebreak reads the round trip and the
//! loss from the receiver reports Discord's stream server sends about the
//! video, which a queue at the sender's router lengthens too.
//!
//! The server passes on reports a viewer made as well as its own, about the
//! same video SSRC, so each end's count is kept apart: what the uplink carried
//! is the fastest of their rates, and a report that lags behind the count it is
//! measured from says nothing rather than saying the path carried nothing.
//!
//! It starts below the cap, raises the target a little each report while
//! the round trip stays near the lowest seen, and lowers it below what the
//! server received when the round trip climbs well over that or packets are
//! lost, then holds. It doesn't rise far past what the encoder sends, so a
//! calm picture can't take it to a rate the uplink never carried, and near
//! the rate it last backed off from it rises slowly. The cap is Discord's
//! for the stream's height, or the server's estimate (REMB) when that's
//! lower.

use std::{
    collections::VecDeque,
    fmt,
    time::{Duration, Instant},
};

use crate::rtp::Reception;

mod controller;

/// The lowest bit/s a stream is sent at, what Discord's client gives a
/// screen.
pub const FLOOR: u64 = 500_000;

/// The most a stream starts at, below the cap for 1080p, about what
/// Discord's client trials 1080p30 at for accounts without Nitro.
const START: u64 = 2_500_000;

/// A round trip this far over the lowest is a queue building.
const QUEUING: Duration = Duration::from_millis(60);

/// For this many reports in a row.
const QUEUING_REPORTS: u32 = 2;

/// A round trip within this of the lowest leaves room to send more.
const NEAR: Duration = Duration::from_millis(25);

/// Packets lost since the last report, out of 256, past which the target
/// drops: 10%, as libwebrtc's loss-based control.
const LOSSY: u8 = 26;

/// And past which it doesn't rise: 2%.
const SOME_LOSS: u8 = 5;

/// Each drop takes the target to this share, in hundredths, of what the
/// server received.
const BACK_OFF: u64 = 85;

/// Each rise adds this share, in hundredths: about 17 s from the start to
/// 1080p's cap, with a report a second.
const RAMP: u64 = 8;

/// Near the rate it last backed off from, from this share of it in
/// hundredths, each rise adds a hundredth of that rate instead.
const NEAR_CAPACITY: u64 = 80;

/// Past this share of that rate, in hundredths, the uplink carries more than
/// it did, and the target rises by [`RAMP`] again.
const PAST_CAPACITY: u64 = 115;

/// The target doesn't rise past this share of what was sent, in hundredths.
const HEADROOM: u64 = 150;

/// What was sent is measured over this long, in slices of [`SLICE`], so it
/// follows a picture that gets busy within a report or two.
const SENDING: Duration = Duration::from_millis(500);

const SLICE: Duration = Duration::from_millis(50);

/// What the server received is measured between reports at least this far
/// apart; Discord's come about two a second.
const RECEIVING: Duration = Duration::from_millis(400);

/// A rate received past this many times the cap is a report that doesn't
/// add up, as after the sequence numbers restart.
const UNLIKELY: u64 = 4;

/// After a drop, the target doesn't rise for this long.
const HOLD: Duration = Duration::from_secs(3);

/// The lowest round trip is the lowest of those measured this long ago or
/// since, so a path that changes gets a new one.
const BASELINE: Duration = Duration::from_secs(60);

/// How many times the target a frame's packets, and those a viewer asked for
/// again, may go out at, in percent: libwebrtc's pacer's 2.5.
pub(crate) const PACE: u64 = 250;

/// And while the path is dropping packets that are then asked for again, half
/// that: a burst past what the path carries is what lost them.
pub(crate) const SLOW_PACE: u64 = PACE / 2;

/// How long the pace stays down after the last packet asked for again.
const SETTLED: Duration = Duration::from_secs(10);

/// The most a copy put on the wire is assumed to still be on its way: half a
/// round trip, and no more than this. An Icebreak viewer asks again every 100 ms
/// while it holds a gap, and libwebrtc's a round trip after the last ask, so
/// an answer held longer than this is one the request after it should get
/// instead.
const IN_FLIGHT: Duration = Duration::from_millis(100);

/// The bit/s a stream starts at under `cap`.
pub fn start(cap: u64) -> u64 {
    cap.clamp(FLOOR, START)
}

/// Why the target changed, for the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// The round trip stayed near the lowest.
    Ramp,
    /// The round trip climbed well over the lowest: a queue is building.
    Queuing,
    /// Receiver reports said packets were lost.
    Loss,
    /// The cap or Discord's estimate fell below the target.
    Cap,
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Ramp => "the round trip stayed short",
            Self::Queuing => "the round trip grew: the uplink is queuing",
            Self::Loss => "packets were lost",
            Self::Cap => "the cap or Discord's estimate is lower",
        })
    }
}

/// What went out in [`SLICE`] from `at`.
struct Slice {
    at: Instant,
    bytes: u64,
    packets: u64,
}

/// Where a receiver report left the server's count of the video: when it
/// came, the highest sequence number received, extended, and the packets
/// lost so far.
#[derive(Clone, Copy)]
struct Received {
    at: Instant,
    highest: u32,
    lost: u32,
}

/// The most ends whose counts of the video are kept apart: Discord's stream
/// server, and the viewers whose reports it passes on.
const REPORTERS: usize = 4;

/// One end's count of the video, the bit/s between its last two reports, and the
/// round trips it measured: the path to one end is its own, and a viewer further
/// away than the server is not a queue on the uplink.
struct Reporter {
    ssrc: u32,
    /// The report the next count is measured from, and when it came.
    counted: Received,
    /// The bit/s its reports measured, while it went on reporting.
    received: Option<u64>,
    /// Round trips this end measured within [`BASELINE`], oldest first.
    trips: VecDeque<(Instant, Duration)>,
    /// Reports from this end in a row whose round trip said a queue was
    /// building.
    queuing: u32,
}

/// How long the server's estimate speaks for the path. Its reports come as often
/// as viewers' receivers send them, so a stream somebody watches never sees it
/// lapse; one that does lapse — a viewer who left, a socket gone quiet — is not
/// news about the path now, and the cap speaks again.
const ESTIMATE_LIFE: Duration = Duration::from_secs(5);

pub struct Controller {
    target: u64,
    /// Discord's cap for the stream's height.
    cap: u64,
    /// The server's estimate (REMB), once it sent one, and when: an estimate
    /// speaks for the path as it was when its report was made, and one the
    /// server stopped repeating is not news about the path now.
    estimate: Option<(u64, Instant)>,
    /// Until when the target doesn't rise.
    held: Option<Instant>,
    /// The bit/s the server received when it last backed off, which is what
    /// the uplink carried then, until the target rises well past it.
    capacity: Option<u64>,
    /// When a viewer last asked for a packet again.
    repaired: Option<Instant>,
    /// What went out within [`SENDING`], oldest first, video and resends,
    /// and when the first packet did.
    slices: VecDeque<Slice>,
    first: Option<Instant>,
    /// Each end's count of the video, a report at a time: Discord's server and
    /// the viewers it passes on speak about the same SSRC, and one end's count
    /// isn't the next step of another's.
    reporters: Vec<Reporter>,
}

#[cfg(test)]
mod tests;
