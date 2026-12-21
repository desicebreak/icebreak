//! Records the private test display at 60 frames a second, for
//! `scripts/ui-session do 'record start NAME'`.
//!
//!   record_host > frames
//!
//! It asks Weston for the output's framebuffer through weston_capture_v1,
//! which Weston offers with `--debug`, into shared-memory buffers, and on a
//! steady 60 Hz clock writes the newest captured frame to standard output.
//! The first line is `WIDTH HEIGHT PIXEL_FORMAT`, the format as ffmpeg names
//! it, such as bgra; raw frames follow, top row last, as the GL renderer
//! reads them, so a player needs ffmpeg's vflip. A tick with no new capture
//! writes the last frame again, so the video lasts as long as the recording
//! did. SIGINT or SIGTERM ends it; it then reports on standard error how many
//! frames it captured, wrote and repeated.
//!
//! Each capture makes Weston repaint once, so a still window captures as
//! often as a busy one; a frame counts as changed when its pixels differ
//! from the one written before it. Weston's headless backend repaints at
//! most every 17 ms or so, its 16 ms frame timer and a least 1 ms delay
//! together, so about 58.5 captures a second fill 60 ticks: a minute holds
//! about 90 repeats even with every repaint captured. That needs a repaint
//! window of a whole frame, which scripts/ui-session gives Weston; with its
//! default 7 ms, Weston repaints a busy display about 39 times a second.
//!
//! With `--rows X0 X1` it records no video: it captures every repaint,
//! asking for the next capture a refresh after the one before (the output's
//! mode says how long that is), and writes for each
//! the time it completed and, for every row of the framebuffer, the sum of
//! its pixels' channels between columns X0 and X1, for
//! testing/frame_steps.py to tell from them how far a list moved each
//! frame. The first line is `rows WIDTH HEIGHT X0 X1`; each frame is then a
//! little-endian u64 of CLOCK_MONOTONIC nanoseconds, the clock of Weston's
//! timeline, and HEIGHT u32s, top row last as above.
//!
//! It runs only on the isolated test display, as scripts/framework-input does.

#[cfg(target_os = "linux")]
fn main() {
    if let Err(error) = linux::run() {
        eprintln!("record_host: {error}");
        std::process::exit(1);
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {}

#[cfg(target_os = "linux")]
#[allow(
    clippy::all,
    unused_imports,
    non_upper_case_globals,
    non_camel_case_types,
    reason = "wayland-scanner's generated code"
)]
mod protocol {
    use wayland_client;
    use wayland_client::protocol::*;

    pub mod __interfaces {
        use wayland_client::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("../protocols/weston-output-capture.xml");
    }
    use self::__interfaces::*;

    wayland_scanner::generate_client_code!("../protocols/weston-output-capture.xml");
}

#[cfg(target_os = "linux")]
#[path = "record_host/linux.rs"]
mod linux;
