//! Calls: the call screens, the dock, the stage and the popups (docs/client/calls.md).

pub mod area;
pub mod call;
pub mod call_video;
#[cfg(any(target_os = "linux", target_os = "android"))]
mod gpu_orient;
#[cfg(target_os = "linux")]
pub mod gpu_pictures;
#[cfg(target_os = "android")]
#[path = "gpu_pictures_android.rs"]
pub mod gpu_pictures;
pub mod playback;
pub mod voice;
pub mod voice_message;
