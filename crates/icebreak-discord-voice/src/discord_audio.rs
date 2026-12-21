//! Discord voice's audio on this machine. LiveKit's device module only serves
//! its own calls, so Discord voice opens the chosen microphone and speakers
//! itself, through [`icebreak_audio::audio_io`]. The microphone goes through WebRTC's
//! echo cancellation, DeepFilterNet's noise suppression (or RNNoise's),
//! WebRTC's gain control (both WebRTC's in sonora's Rust port; see [`apm`]),
//! Icebreak's leveling and the microphone's volume, and a gate that speech
//! opens; or, raw, as it comes, in mono or stereo ([`icebreak_audio::voice_modules`]).
use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError},
    },
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow};
use icebreak_discord_voice_net::voice::{CHANNELS, Microphone, SAMPLE_RATE, Surplus, Track};

mod apm;
mod devices;
mod gate;
mod processing;
mod request;
mod speakers;

use apm::Apm;
pub use devices::{Capture, GateMeter, MicrophoneThread, Reverse, Speakers};
use devices::{CaptureRequest, MeterShared};
use gate::{BEFORE_OPENING, Gate};
#[cfg(test)]
use icebreak_discord_voice_net::voice::{FRAME, Listener};
pub use processing::capture;
use processing::{Processing, Raw, boost, measure};
use request::open_microphone;
pub use speakers::speakers;
use speakers::{BLOCK, ECHO_DELAY_MS, Pace};

use icebreak_audio::{
    audio_io::{LastingInput, LastingOutput},
    noise::{Denoiser, PAIR, Sent},
};

/// Whether Discord voice has audio on this platform yet.
pub const AVAILABLE: bool = icebreak_audio::audio_io::AVAILABLE;

pub use icebreak_audio::hearing::Hearing;
use icebreak_audio::hearing::{SPEAKING_FLOOR, decibels, recycle};

#[cfg(test)]
mod tests;
