//! No tray of Icebreak's own on Android and iOS: the system has no tray, and
//! leaving the window goes to the launcher, not into a tray. `tray.rs` is the
//! desktop's.

use std::{path::Path, sync::Arc};

use icebreak_protocol::desktop::{Desktop, IconChoice, IconTarget, Tell};

use icebreak_rune_kit::activation::Token;

/// Never a tray, so closing the window ends Icebreak, as where no tray host
/// runs.
pub fn start(
    _desktop: Arc<dyn Desktop>,
    _tell: Tell,
    _root: &Path,
    _source: IconTarget,
    _choice: &IconChoice,
    _token: Arc<Token>,
) -> Option<Box<dyn icebreak_protocol::desktop::Tray>> {
    None
}
