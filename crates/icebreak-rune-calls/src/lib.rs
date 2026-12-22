//! Calls: the call screens, the dock, the stage and the popups (docs/client/calls.md).

pub mod area;
pub mod call;
pub mod call_video;
#[cfg(any(target_os = "linux", target_os = "android", windows))]
mod colours;
#[cfg(any(target_os = "linux", target_os = "android", windows))]
#[cfg_attr(windows, path = "gpu_pictures/windows.rs")]
#[cfg_attr(target_os = "android", path = "gpu_pictures/android.rs")]
pub mod gpu_pictures;
#[cfg(any(target_os = "linux", target_os = "android", windows))]
mod orient;
pub mod playback;
pub mod voice;
pub mod voice_message;
