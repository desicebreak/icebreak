//! Where a video file's GPU pictures go, the window's end of the socket it
//! handed the worker, and whether anything there shows them.

use std::time::{Duration, Instant};

use icebreak_media_hw::{
    frame::DmabufFrame,
    linux::{FrameSender, RenderNode, channel::MOST_HELD},
};

/// The window's GPU, for a video file to decode on, and its socket.
pub struct VideoGpu {
    pub node: RenderNode,
    /// The `(fourcc, modifier)` pairs the window imports.
    pub importable: Vec<(u32, u64)>,
    pub sender: FrameSender,
}

/// How long nothing shows the pictures before decoding rests: a flick of
/// the conversation past the video doesn't stop it.
const REST_AFTER: Duration = Duration::from_millis(500);
/// How often a window that stopped taking pictures is woken, to take them
/// once it's drawn again.
const WAKE_EVERY: Duration = Duration::from_millis(500);

pub(super) struct Screen {
    sender: FrameSender,
    hidden_since: Option<Instant>,
    woken: Instant,
}

impl Screen {
    pub(super) fn new(sender: FrameSender) -> Self {
        Self {
            sender,
            hidden_since: None,
            woken: Instant::now(),
        }
    }

    /// Whether nothing has shown the pictures for a while: the window says
    /// so, or has stopped taking them. Hears which it let go too.
    pub(super) fn blind(&mut self) -> bool {
        let unseen = self.sender.unseen();
        if unseen && self.woken.elapsed() >= WAKE_EVERY {
            self.woken = Instant::now();
            icebreak_model::frames::tell();
        }
        if !(self.sender.hidden() || unseen) {
            self.hidden_since = None;
            return false;
        }
        self.hidden_since.get_or_insert_with(Instant::now).elapsed() >= REST_AFTER
    }

    /// Whether the window can take another picture now.
    pub(super) fn has_room(&mut self) -> bool {
        self.sender.held() < MOST_HELD
    }

    /// Sends the picture showing at `time`; false, dropping it, while the
    /// window takes none.
    pub(super) fn send(&mut self, frame: DmabufFrame, time: u64) -> bool {
        match self.sender.send_timed(frame, time) {
            Ok(sent) => {
                if sent {
                    icebreak_model::frames::tell();
                }
                sent
            }
            Err(error) => {
                tracing::debug!(
                    error = format!("{error:#}"),
                    "could not send a video picture"
                );
                false
            }
        }
    }

    /// Has the window forget buffers no picture comes in again.
    pub(super) fn forget(&mut self, ids: &[u64]) {
        for &id in ids {
            if let Err(error) = self.sender.forget(id) {
                tracing::debug!(error = format!("{error:#}"), "could not let go of a buffer");
            }
        }
    }
}
