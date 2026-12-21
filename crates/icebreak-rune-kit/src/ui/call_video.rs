//! State the window keeps between frames for `view/call_video`.

use icebreak_model::picture::Feed;
use rune::Pixels;
use std::collections::HashMap;

#[derive(Default)]
pub struct CallVideoUi {
    /// Preview camera feed requested by Settings → Voice & Video.
    pub preview_feed: Option<Feed>,
    pub preview_frame: Option<Pixels>,
    /// Live camera frames keyed by participant ID.
    pub participant_frames: HashMap<String, Pixels>,
    /// Live preview frame of this account's shared screen.
    pub share_frame: Option<Pixels>,
    /// Live frames of watched remote streams keyed by participant ID.
    pub watching_frames: HashMap<String, Pixels>,
}
