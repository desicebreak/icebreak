//! On Linux video decodes only on the GPU: what no GPU here decodes,
//! nothing does, and the window says the stream's video can't be decoded.

use std::convert::Infallible;

use icebreak_discord_voice_net::stream_connection::ReceivedFrame;

use super::*;

pub(super) struct CpuWatch(Infallible);

impl CpuWatch {
    pub(super) fn open() -> Option<Self> {
        None
    }

    pub(super) fn decodes(&self) -> Vec<Codec> {
        match self.0 {}
    }

    pub(super) fn takes(&self, _codec: Codec) -> bool {
        match self.0 {}
    }

    pub(super) fn engine(&self) -> &str {
        match self.0 {}
    }

    #[expect(
        clippy::needless_pass_by_ref_mut,
        reason = "the CPU's decode off Linux writes the picture"
    )]
    pub(super) fn decode(
        &mut self,
        _frame: &ReceivedFrame,
        _writer: &mut Writer,
        _bounds: (u32, u32),
        _show: bool,
    ) -> Result<Option<(u32, u32)>> {
        match self.0 {}
    }
}
