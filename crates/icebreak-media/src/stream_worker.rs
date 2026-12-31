//! Go Live and video playback run in a worker, so screen capture, video
//! codecs and stream connections take memory only while in use. Each worker
//! does one job: shares this account's screen, shows one other person's
//! stream, or plays one video or sound file.
//!
//! On desktop the worker is a process of its own, `icebreak --stream-worker`
//! ([`process`]): a crash ends only it, and its memory goes as it exits. On
//! Android and iOS, which don't let an app start its program again, the same
//! job loop runs on a thread ([`thread`]).
//!
//! A job is one [`Job`]; [`Report`]s come back, and [`Control`]s go in while
//! it runs. A process takes them as JSON lines on its standard input and
//! output, where a `stop` line, or closing its input, ends the job; a thread
//! takes them over channels. Once Discord has started a stream, a
//! [`Control::Send`] hands the worker the stream's server, and it sends the
//! video there; a [`Control::Switch`] shares another screen, window or camera
//! on the same stream. Frames go to the UI through [`icebreak_model::frames`].

use std::{
    io::{BufRead, BufReader, Write},
    path::PathBuf,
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

#[cfg(target_os = "android")]
mod android_share;
#[cfg(target_os = "linux")]
mod camera_wire;
#[cfg(target_os = "linux")]
mod camera_worker;
#[cfg(target_os = "linux")]
mod cameras;
mod capture;
#[cfg(not(target_os = "linux"))]
mod cpu_share;
mod engines;
#[cfg(target_os = "linux")]
mod gpu_share;
#[cfg(not(target_os = "linux"))]
mod outgoing;
mod process;
mod relay;
mod serve;
mod sink;
mod thread;
mod thumbnail;
mod types;
mod watch;
#[cfg(any(d3d11enc, test))]
mod windows_share;
mod worker;

#[cfg(target_os = "linux")]
pub use camera_worker::{CameraWorker, camera_decodes, known_gpu_decodes};
use capture::glance;
#[cfg(not(target_os = "linux"))]
use cpu_share::{Captured, test_pattern};
// A Windows x64 share stays on the graphics card where it can, and a phone's
// screen goes to its encoder without passing through here; the CPU's path,
// `capture_screen`, is theirs for the rest.
#[cfg(target_os = "android")]
use android_share::share_screen;
#[cfg(target_os = "android")]
pub use android_share::{Screen, ScreenHeard, Surface, set_screen};
#[cfg(not(any(target_os = "linux", target_os = "android", d3d11enc)))]
use cpu_share::capture_screen as share_screen;
use relay::Relay;
pub use serve::{Host, run, set_host};
use sink::{REST_AFTER, Sink, Sound, retry_first_picture};
use types::picked;
pub use types::{
    Control, Engines, GpuTarget, Job, Report, Shareable, Source, pick, portal_picks, shareable,
};
#[cfg(target_os = "linux")]
pub(crate) use watch::picture_wait;
use watch::{Shows, next_frame, watch};
#[cfg(d3d11enc)]
use windows_share::share_screen;
pub use worker::{Worker, hides_cursor, set_hardware_encoding, set_hide_cursor};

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

/// The codecs a stream can come in, most wanted first, as the hardware
/// decoders name them.
#[cfg(any(target_os = "linux", target_os = "android"))]
const CODECS: [(Codec, icebreak_media_hw::VideoCodec); 5] = [
    (Codec::Av1, icebreak_media_hw::VideoCodec::Av1),
    (Codec::H265, icebreak_media_hw::VideoCodec::H265),
    (Codec::H264, icebreak_media_hw::VideoCodec::H264),
    (Codec::Vp9, icebreak_media_hw::VideoCodec::Vp9),
    (Codec::Vp8, icebreak_media_hw::VideoCodec::Vp8),
];

#[cfg(any(target_os = "linux", target_os = "android"))]
fn hardware(codec: Codec) -> Option<icebreak_media_hw::VideoCodec> {
    CODECS
        .iter()
        .find(|&&(rtp, _)| rtp == codec)
        .map(|&(_, codec)| codec)
}

#[cfg_attr(target_os = "linux", path = "stream_worker/gpu_watch.rs")]
#[cfg_attr(target_os = "android", path = "stream_worker/android_gpu_watch.rs")]
#[cfg_attr(d3d11va, path = "stream_worker/d3d11_watch.rs")]
#[cfg_attr(
    not(any(target_os = "linux", target_os = "android", d3d11va)),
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

/// The largest preview of the shared screen the UI shows: the largest
/// stream's own size.
const PREVIEW: (u32, u32) = Resolution::Source.bounds();
/// How often a second a share looks for a new picture at most, faster than
/// any screen draws. A higher rate asked for would only spin.
const FASTEST: u32 = 1000;

/// The frame rate a share runs at for the one asked, which can be any.
pub(crate) fn share_fps(asked: u32) -> u32 {
    asked.clamp(1, FASTEST)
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
