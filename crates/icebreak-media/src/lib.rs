//! Icebreak's pictures and video: the decoders for pictures, stickers and
//! video files, the Go Live encoders and decoders, the camera, the video
//! player and the stream worker that runs them in a process of its own. The C
//! sources in `native/` use standalone codec libraries on Linux. `icebreak-core` re-exports every module at its old path.

#[cfg(all(target_os = "linux", feature = "gpu"))]
pub mod call_share;
pub mod camera;
#[cfg(feature = "discord")]
pub mod clip;
#[cfg(feature = "discord")]
pub mod decode;
pub mod decoders;
pub mod dominant_colour;
#[cfg(feature = "discord")]
pub mod encode;
#[cfg(feature = "discord")]
mod lottie;
#[cfg(target_os = "linux")]
pub mod pipewire;
#[cfg(feature = "discord")]
pub mod playback;
#[cfg(all(target_os = "linux", feature = "gpu"))]
mod screen_pick;
#[cfg(feature = "discord")]
pub mod sound_file;
#[cfg(feature = "discord")]
pub mod stream_worker;
#[cfg(feature = "discord")]
pub mod video;
#[cfg(feature = "discord")]
pub mod video_player;
pub mod voice_devices;

// libwebrtc's archive, where libyuv and the camera's C++ symbols are, for the
// tests of the decoders and the camera.
#[cfg(all(test, not(target_os = "linux")))]
use webrtc_sys as _;

#[cfg(feature = "discord")]
mod packed;

/// Runs `work`, long and wanted by nobody waiting, on a thread that gives way
/// to everything else on the machine (on Linux; elsewhere it runs as it is).
pub fn quietly<T: Send>(work: impl FnOnce() -> T + Send) -> T {
    #[cfg(target_os = "linux")]
    let work = || {
        // SAFETY: plain values. Zero names the calling thread, which only
        // this work runs on.
        let _ = unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, 19) };
        work()
    };
    std::thread::scope(|scope| match scope.spawn(work).join() {
        Ok(done) => done,
        Err(panic) => std::panic::resume_unwind(panic),
    })
}
