//! Plays a video file in the stream worker ([`crate::stream_worker::Job::Play`]),
//! so FFmpeg reads files people sent outside Icebreak's window, and its memory
//! goes when playing stops. The file may still be downloading, in any order
//! ([`crate::playback`]): a read waits for the bytes it needs, and reports
//! where it waits, so the download can go there.
//!
//! Three threads share one [`State`]: the decoder fills queues of pictures
//! and sound, a few hundred milliseconds ahead; the sound thread plays the
//! sound on PulseAudio, matched to the clock; and the job's own thread shows
//! each picture when the clock reaches it, takes Icebreak's controls and reports
//! back. The clock is the system's, held while there's nothing to play, as
//! when the download falls behind.
//!
//! On Linux, a video's pictures decode on the GPU the window draws on where it
//! can ([`pictures`]), and reach the window as DMA-BUFs.
//!
//! On Android the decoder is the phone's own (`android`, reading files through
//! `demux`): pictures stay on the GPU, and while nothing shows them the codecs
//! are let go of and playing waits.
//!
//! A sound file, such as an MP3 or a WAV, plays the same way with no
//! pictures: its decoder fills only the sound's queue, and the job's thread
//! reports the clock's time ([`Report::Played`]) in their place.

use std::{
    collections::VecDeque,
    fs::File,
    io::{Read, Seek, SeekFrom},
    sync::{
        Arc, Condvar, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
        mpsc as channel,
    },
    time::{Duration, Instant},
};

use anyhow::{Context, Result};

use icebreak_audio::audio_io::Output;
use icebreak_model::frames::Writer;

use crate::{
    stream_worker::{Control, Report},
    video::{Source, Video, fit},
};

/// Whether video files play here: iOS has no video decoder yet, so only
/// sound files do there. An Android phone without a decoder for a video says
/// so when it opens it.
pub const PLAYS_VIDEOS: bool = cfg!(not(target_os = "ios"));

#[cfg(target_os = "android")]
mod android;
mod decode;
#[cfg(any(target_os = "android", test))]
mod demux;
mod download;
mod pictures;
mod player;
#[cfg(target_os = "linux")]
mod screen;

pub use decode::Resampler;
use decode::{decode, play_sound};
use download::Download;
pub use download::Progress;
pub(crate) use download::Ranges;
use player::{Opened, Picture, Shared, Sound};
pub use player::{Playing, play};
#[cfg(target_os = "linux")]
pub use screen::VideoGpu;
/// Elsewhere no video file decodes on a GPU here.
#[cfg(not(target_os = "linux"))]
pub enum VideoGpu {}

/// What the sound plays at: 48 kHz stereo, as Icebreak's other sound does.
const RATE: u32 = 48_000;
const CHANNELS: usize = 2;
/// How far ahead the decoder fills its queues.
const QUEUED_PICTURES: usize = 8;
const QUEUED_SOUND_MS: u64 = 2_000;
/// How far ahead the decoder keeps sound while the pictures' queue is full.
const SOUND_AHEAD_MS: u64 = 500;
/// How far sound may stray from the clock before it's skipped or waited for.
const SOUND_SLACK_MS: u64 = 80;
/// How often a sound file's time goes to Icebreak as it plays.
const PLAYED_EVERY_MS: u64 = 250;

#[cfg(test)]
mod tests;
