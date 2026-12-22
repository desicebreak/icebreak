//! Where streams don't decode on the GPU yet: the CPU decodes them all.

use std::convert::Infallible;

use super::*;
use icebreak_discord_voice_net::rtp::Orientation;

pub(super) struct GpuWatch(Infallible);

impl GpuWatch {
    pub(super) fn open(
        _target: Option<&super::types::GpuTarget>,
        _writer: &mut Writer,
    ) -> Option<Self> {
        None
    }

    pub(super) fn decodes(&self) -> Vec<Codec> {
        match self.0 {}
    }

    pub(super) fn takes(&self, _codec: Codec) -> bool {
        match self.0 {}
    }

    pub(super) fn unsupported(_error: &anyhow::Error) -> bool {
        false
    }

    pub(super) fn engine(&self) -> &str {
        match self.0 {}
    }

    pub(super) fn hidden(&self) -> bool {
        match self.0 {}
    }

    #[expect(
        clippy::needless_pass_by_ref_mut,
        reason = "the signature is gpu_watch.rs's, whose decoder changes"
    )]
    pub(super) fn rest(&mut self) {
        match self.0 {}
    }

    pub(super) fn unseen(&mut self) -> bool {
        match self.0 {}
    }

    #[expect(
        clippy::needless_pass_by_ref_mut,
        reason = "the signature is gpu_watch.rs's, whose decoder changes"
    )]
    pub(super) fn decode(
        &mut self,
        _codec: Codec,
        _data: &[u8],
        _orientation: Orientation,
        _show: bool,
    ) -> Result<Option<(u32, u32)>> {
        match self.0 {}
    }
}
