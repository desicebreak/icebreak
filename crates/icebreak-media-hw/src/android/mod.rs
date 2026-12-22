//! Video decoded by a phone's own hardware, through `MediaCodec`, into
//! AHardwareBuffers the window imports: no pixel reaches the CPU. See
//! docs/client/video.md.

mod decoder;
mod mailbox;
mod picture;
mod probe;

pub use decoder::{Output, VideoDecoder, VideoSetup};
pub use mailbox::{FrameReceiver, FrameSender, mailbox};
pub use picture::HardwareBufferFrame;
pub use probe::{Choice, ENGINE, SOFTWARE, capabilities, mime};

#[cfg(test)]
mod tests;
