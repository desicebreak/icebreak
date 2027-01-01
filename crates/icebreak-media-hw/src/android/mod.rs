//! Video on a phone's own hardware, through `MediaCodec`: decoded into
//! AHardwareBuffers the window imports, and encoded from a surface the system
//! draws the screen on. No pixel reaches the CPU. See docs/client/video.md.

mod audio;
mod decoder;
mod encoder;
mod mailbox;
mod picture;
mod probe;

pub use audio::{AudioDecoder, AudioOutput};
pub use decoder::{Output, VideoDecoder, VideoSetup};
pub use encoder::{SurfaceEncoder, SurfaceSetup};
pub use mailbox::{FrameReceiver, FrameSender, mailbox};
/// Where an encoder's pictures are drawn, which `to_surface` hands to Java.
pub use ndk::native_window::NativeWindow;
pub use picture::HardwareBufferFrame;
pub use probe::{Choice, ENGINE, SOFTWARE, capabilities, mime};

#[cfg(test)]
mod tests;
