//! The pictures that stay on the GPU: a Linux worker sends them as DMA-BUFs,
//! a Windows one hands them over in shared textures, and Android's, on a
//! thread of this process, leaves AHardwareBuffers in a mailbox.

#[cfg(target_os = "android")]
pub(super) use icebreak_media_hw::android::FrameReceiver as Receiver;
#[cfg(target_os = "linux")]
pub(super) use icebreak_media_hw::linux::FrameReceiver as Receiver;
#[cfg(windows)]
pub(super) use icebreak_media_hw::win::Receiver;

use super::Frames;
#[cfg(target_os = "android")]
use super::{TELL, Writer};

impl Frames {
    /// Takes GPU pictures from `receiver` as well as the slots'.
    #[cfg(not(target_os = "android"))]
    pub fn set_gpu(&self, receiver: Receiver) {
        let _ = self.gpu.set(receiver);
    }

    /// The newest GPU picture, if one arrived since the last call. A
    /// worker gone or a broken message gives none; the worker's end says
    /// why.
    #[cfg(target_os = "linux")]
    pub fn take_gpu(&self) -> Option<icebreak_media_hw::linux::DmabufFrame> {
        self.take_gpu_timed().map(|(picture, _)| picture)
    }

    /// As [`Self::take_gpu`], with when the picture shows in a video file.
    #[cfg(target_os = "linux")]
    pub fn take_gpu_timed(&self) -> Option<(icebreak_media_hw::linux::DmabufFrame, Option<u64>)> {
        let receiver = self.gpu.get()?;
        receiver
            .take_timed()
            .inspect_err(|error| tracing::debug!(error = format!("{error:#}"), "no GPU picture"))
            .ok()
            .flatten()
    }

    /// The newest GPU picture, if one arrived since the last call.
    #[cfg(windows)]
    pub fn take_gpu(&self) -> Option<icebreak_media_hw::win::SharedPicture> {
        self.gpu.get()?.take()
    }

    /// The newest GPU picture, if one arrived since the last call.
    #[cfg(target_os = "android")]
    pub fn take_gpu(&self) -> Option<icebreak_media_hw::android::HardwareBufferFrame> {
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

/// Gives `writer`, on a thread of this process, the mailbox it leaves GPU
/// pictures in for `frames`.
#[cfg(target_os = "android")]
pub(super) fn connect(frames: &Frames, writer: &mut Writer) {
    let tell = writer.tell;
    let (sender, receiver) = icebreak_media_hw::android::mailbox(move || {
        if let Some(tell) = tell.or_else(|| TELL.get().copied()) {
            tell();
        }
    });
    let _ = frames.gpu.set(receiver);
    writer.gpu = Some(sender);
}
