//! Sharing the screen in a call on the pure-Rust engine, which only Linux
//! has (`rust_sharing`): elsewhere the share button doesn't show, and
//! going live says why.

use icebreak_model::voice::{Command, Resolution, State, StreamQuality};

use super::rust_filming::Publishes;
use crate::rust_webrtc::video::VideoSources;

/// The call doesn't carry this account's screen share.
pub(super) const CAN_SHARE: bool = false;

/// What a share would tell the call: nothing.
pub(super) enum Event {}

pub(super) struct Sharing;

impl Sharing {
    pub(super) fn new(_: &VideoSources) -> Self {
        Self
    }

    pub(super) fn go_live(
        &mut self,
        state: &mut State,
        _: (StreamQuality, Resolution),
        _: Option<&std::path::Path>,
    ) {
        state.error = Some("Screen sharing works in Discord calls for now.".into());
    }

    pub(super) async fn next(&mut self) -> Event {
        std::future::pending().await
    }

    pub(super) async fn on(&mut self, _: &impl Publishes, _: &mut State, event: Event) {
        match event {}
    }

    pub(super) fn quality(&self, _: &mut State, _: &Command, _: Option<&std::path::Path>) -> bool {
        true
    }

    pub(super) fn switch(&self, _: &State) {}

    pub(super) async fn stop(&mut self, _: &mut State) {}

    pub(super) fn show(_: &mut State) {}
}
