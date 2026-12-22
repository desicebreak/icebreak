//! The pictures that stay on the GPU: a Linux worker sends them as
//! DMA-BUFs, a Windows one hands them over in shared textures.

#[cfg(target_os = "linux")]
pub(super) use icebreak_media_hw::linux::FrameReceiver as Receiver;
#[cfg(windows)]
pub(super) use icebreak_media_hw::win::Receiver;

use super::Frames;

impl Frames {
    /// Takes GPU pictures from `receiver` as well as the slots'.
    pub fn set_gpu(&self, receiver: Receiver) {
        let _ = self.gpu.set(receiver);
    }

    /// The newest GPU picture, if one arrived since the last call. A
    /// worker gone or a broken message gives none; the worker's end says
    /// why.
    #[cfg(target_os = "linux")]
    pub fn take_gpu(&self) -> Option<icebreak_media_hw::linux::DmabufFrame> {
        let receiver = self.gpu.get()?;
        receiver
            .take()
            .inspect_err(|error| tracing::debug!(error = format!("{error:#}"), "no GPU picture"))
            .ok()
            .flatten()
    }

    /// The newest GPU picture, if one arrived since the last call.
    #[cfg(windows)]
    pub fn take_gpu(&self) -> Option<icebreak_media_hw::win::SharedPicture> {
        self.gpu.get()?.take()
    }

    /// Says which adapter the window draws on now, for a worker decoding on
    /// the GPU to follow.
    #[cfg(windows)]
    pub fn set_adapter(&self, luid: (i32, u32)) {
        if let Some(receiver) = self.gpu.get() {
            receiver.set_adapter(luid);
        }
    }
}
