//! Go Live runs in a worker process, `icebreak --stream-worker`, so screen
//! capture, video codecs and stream connections take memory only while
//! sharing or watching: the process exits when that stops and the memory
//! goes with it. Each worker shares this account's screen or shows one
//! other person's stream.
//!
//! Icebreak starts the worker with one [`Job`] as a JSON line on its standard
//! input, and reads [`Report`]s back from its standard output. Once Discord
//! has started the stream, a [`Control::Send`] line hands the worker the
//! stream's server, and it sends the video there; a [`Control::Switch`] line
//! shares another screen, window or camera on the same stream. A `stop` line, or
//! closing its input, ends the job. Frames go to the UI through [`icebreak_model::frames`].

use std::{
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Child, ChildStdin, Command, ExitStatus, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc as channel,
    },
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow, bail};
use icebreak_discord_proto::stream::StreamServer;
use icebreak_discord_voice_net::{
    rtp::Codec,
    stream_connection::{self, Link, ReceivedSoFar, StreamReceiver, StreamSender},
};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

#[cfg(not(target_os = "linux"))]
use icebreak_model::picture::I420;
#[cfg(not(target_os = "linux"))]
use livekit::webrtc::video_frame::{I420Buffer, VideoBuffer};

use icebreak_audio::stream_audio;
use icebreak_model::{
    frames::{Frames, Writer},
    picture::fit,
    voice::{
        Ceiling, Delivery, LeftCard, Resolution, StreamAudio, StreamQuality, StreamStats,
        WatchStats,
    },
};

use crate::encode::{self, Effort, Encoder};

mod capture;
#[cfg(not(target_os = "linux"))]
mod cpu_share;
mod engines;
#[cfg(target_os = "linux")]
mod gpu_share;
#[cfg(not(target_os = "linux"))]
mod outgoing;
mod serve;
mod sink;
mod thumbnail;
mod types;
mod watch;
#[cfg(any(d3d11enc, test))]
mod windows_share;
mod worker;

use capture::glance;
#[cfg(not(target_os = "linux"))]
use cpu_share::{Captured, test_pattern};
// A Windows x64 share stays on the graphics card where it can, and goes by
// the CPU's path, `capture_screen`, elsewhere.
#[cfg(all(not(target_os = "linux"), not(d3d11enc)))]
use cpu_share::capture_screen as share_screen;
use serve::HOST;
pub use serve::{Host, run, set_host};
use sink::{REST_AFTER, Sink, Sound, retry_first_picture};
use types::picked;
pub use types::{
    Control, Engines, GpuTarget, Job, Report, Shareable, Source, pick, portal_picks, shareable,
};
use watch::{Shows, next_frame, watch};
#[cfg(d3d11enc)]
use windows_share::share_screen;
pub use worker::{
    Worker, hides_cursor, set_enhanced_preview, set_hardware_encoding, set_hide_cursor,
};

#[cfg_attr(target_os = "linux", path = "stream_worker/x11_capture.rs")]
#[cfg_attr(
    not(any(target_os = "linux", target_os = "android", target_os = "ios")),
    path = "stream_worker/desktop_capture.rs"
)]
#[cfg_attr(
    any(target_os = "android", target_os = "ios"),
    path = "stream_worker/unsupported_capture.rs"
)]
mod desktop_capture;

#[cfg_attr(target_os = "linux", path = "stream_worker/gpu_watch.rs")]
#[cfg_attr(
    not(target_os = "linux"),
    path = "stream_worker/unsupported_gpu_watch.rs"
)]
mod gpu_watch;
#[cfg(target_os = "linux")]
pub use gpu_watch::GpuWatch;

#[cfg_attr(target_os = "linux", path = "stream_worker/no_cpu_watch.rs")]
#[cfg_attr(not(target_os = "linux"), path = "stream_worker/cpu_watch.rs")]
mod cpu_watch;

/// The argument that starts Icebreak as a stream worker.
pub const ARGUMENT: &str = "--stream-worker";

/// Set for a worker whose UI wants to be woken for each frame: it then says
/// so on its reports' line ([`icebreak_model::frames::FRAME_LINE`]).
const FRAME_LINES: &str = "ICEBREAK_FRAME_LINES";

/// The largest preview of the shared screen the UI shows.
pub const PREVIEW_WIDTH: u32 = 1280;
pub const PREVIEW_HEIGHT: u32 = 720;
/// The most frames a second a share is made at: what `voice.go_live` takes
/// (the encoders take as many), above the menu's highest preset.
pub const MOST_FPS: u32 = 120;

/// The frame rate a share runs at for the one asked: 1 to [`MOST_FPS`].
fn share_fps(asked: u32) -> u32 {
    asked.clamp(1, MOST_FPS)
}

/// The largest picture shown of someone else's stream; larger ones are
/// scaled down to it.
pub const WATCH_WIDTH: u32 = 1920;
pub const WATCH_HEIGHT: u32 = 1080;
/// The largest preview Discord shows of a stream, and how often its client
/// sends a new one.
const THUMBNAIL_WIDTH: u32 = 512;
const THUMBNAIL_HEIGHT: u32 = 288;
const THUMBNAIL_EVERY: Duration = Duration::from_secs(5 * 60);
/// How long a shared stream whose connection ended waits for a server
/// Discord moved it to.
const MOVE_GRACE: Duration = Duration::from_secs(5);
/// How often a shared screen reports how it goes out, and a watched stream
/// how it comes in, for the call's details.
const SENDING_EVERY: Duration = Duration::from_secs(1);

#[cfg(test)]
mod tests;
