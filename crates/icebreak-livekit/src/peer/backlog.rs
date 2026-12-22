//! Dropping a video layer's frames while str0m's pacer holds too much of it.
//!
//! The pacer sends at 1.1 times the estimate, so a layer written faster, as
//! one is while the estimate is still falling, queues what it can't send,
//! and the queue can't be emptied once the layer is paused: str0m keeps
//! sending it, which holds the server's viewers on a layer the link doesn't
//! carry, and its packets go ahead of the smaller layers'. So a layer whose
//! frames wait over [`MAX_QUEUED`] drops frames until it has caught up, then
//! asks for a keyframe, as what it dropped leaves its pictures broken.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use str0m::Rtc;
use str0m::media::{Mid, Rid};

/// The longest a layer's frames may wait in str0m's pacer before the next
/// are dropped: a quarter of a second, as long as a picture is worth
/// waiting for on a call.
const MAX_QUEUED: Duration = Duration::from_millis(250);
/// After a layer catches up, how long its frames go however long they wait.
/// The keyframe it asks for is many frames' size, and may take the pacer
/// longer than [`MAX_QUEUED`] to send: dropping what follows it would ask
/// for another, over and over, and no picture would ever move.
const KEYFRAME_GRACE: Duration = Duration::from_secs(1);

/// How long the oldest packet of the layer `rid` of `mid` still to be sent
/// has waited in str0m's pacer, as of `now`.
pub(super) fn queued(rtc: &mut Rtc, mid: Mid, rid: Option<Rid>, now: Instant) -> Option<Duration> {
    let first = rtc
        .direct_api()
        .stream_tx_by_mid(mid, rid)?
        .queue_info()?
        .first_unsent()?;
    Some(now.saturating_duration_since(first))
}

/// What to do with a layer's next frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    Write,
    Drop,
    /// The layer has caught up: drop this frame, which follows dropped
    /// ones, and ask the encoder for a keyframe.
    DropAndAskKeyframe,
}

#[derive(Clone, Copy, Debug)]
enum Layer {
    Dropping,
    /// Since when it has caught up, and waits for its keyframe to go.
    CaughtUp(Instant),
}

/// The layers, by m-line and simulcast rid, that are behind or were lately.
#[derive(Default)]
pub(super) struct Backlog(HashMap<(Mid, Option<Rid>), Layer>);

impl Backlog {
    /// The verdict on the next frame of `layer`, whose oldest packet still
    /// to be sent has waited `queued`.
    pub(super) fn next(
        &mut self,
        layer: (Mid, Option<Rid>),
        queued: Option<Duration>,
        now: Instant,
    ) -> Verdict {
        if let Some(&Layer::CaughtUp(since)) = self.0.get(&layer)
            && now.saturating_duration_since(since) < KEYFRAME_GRACE
        {
            return Verdict::Write;
        }
        if queued.is_some_and(|queued| queued > MAX_QUEUED) {
            self.0.insert(layer, Layer::Dropping);
            return Verdict::Drop;
        }
        match self.0.remove(&layer) {
            Some(Layer::Dropping) => {
                self.0.insert(layer, Layer::CaughtUp(now));
                Verdict::DropAndAskKeyframe
            }
            Some(Layer::CaughtUp(_)) | None => Verdict::Write,
        }
    }
}

#[cfg(test)]
mod tests;
