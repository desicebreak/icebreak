//! Calls: the call screens, the dock, the stage and the popups (docs/client/calls.md).

pub mod area;
pub mod call;
pub mod call_video;
#[cfg(target_os = "linux")]
pub mod gpu_pictures;
pub mod playback;
pub mod voice;
pub mod voice_message;
