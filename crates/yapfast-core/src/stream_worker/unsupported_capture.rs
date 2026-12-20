//! Screen and window capture where libwebrtc has none, on Android and iOS:
//! nothing to list, and starting a capture fails. A camera still works.

use std::sync::{Arc, Mutex, atomic::AtomicBool};

use anyhow::{Result, bail};
use livekit::webrtc::video_frame::I420Buffer;

use super::{Captured, Shareable, Sink, Source};

pub(super) fn screens_and_windows() -> Vec<Shareable> {
    Vec::new()
}

/// What [`start`] would hand back: nothing is ever captured.
pub(super) struct Capturer;

impl Capturer {
    pub(super) fn capture_frame(&mut self) {}
}

pub(super) fn start(
    _source: Source,
    _sink: &Arc<Mutex<Sink>>,
    _include_cursor: bool,
) -> Result<(Capturer, String, Arc<Mutex<Captured>>)> {
    bail!("Screen sharing isn't available on this system.")
}

pub(super) fn glance_at(_id: u64, _window: bool, _stop: &AtomicBool) -> Result<Option<I420Buffer>> {
    bail!("Screen sharing isn't available on this system.")
}
