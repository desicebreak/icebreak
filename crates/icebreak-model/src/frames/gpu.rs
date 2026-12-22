//! Pictures that stay on the GPU beside the slots': on Linux DMA-BUFs over a
//! socket the worker sends them by; on Android AHardwareBuffers in a mailbox
//! the worker's thread leaves them in.

use super::*;

#[cfg(target_os = "android")]
use icebreak_media_hw::android::{FrameReceiver, HardwareBufferFrame as Picture};
#[cfg(target_os = "linux")]
use icebreak_media_hw::linux::{DmabufFrame as Picture, FrameReceiver};

/// The window's end of the GPU pictures.
pub(super) type Receiver = FrameReceiver;

impl Frames {
    /// Takes GPU pictures from `receiver` as well as the slots'.
    #[cfg(target_os = "linux")]
    pub fn set_gpu(&self, receiver: FrameReceiver) {
        let _ = self.gpu.set(receiver);
    }

    /// Whether the pictures stay on the GPU: [`Self::take_gpu`] has them.
    pub fn on_gpu(&self) -> bool {
        self.gpu.get().is_some()
    }

    /// The newest GPU picture, if one arrived since the last call. A
    /// worker gone or a broken message gives none; the worker's end says
    /// why.
    pub fn take_gpu(&self) -> Option<Picture> {
        let receiver = self.gpu.get()?;
        #[cfg(target_os = "linux")]
        return receiver
            .take()
            .inspect_err(|error| tracing::debug!(error = format!("{error:#}"), "no GPU picture"))
            .ok()
            .flatten();
        #[cfg(target_os = "android")]
        receiver.take()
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
