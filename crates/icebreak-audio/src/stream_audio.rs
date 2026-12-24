//! Go Live's sound. Sharing: what every other application plays, mixed
//! into 20 ms Opus frames for the stream. Icebreak's own sound is left out, so
//! viewers never hear the call echoed back, as Discord's client and Vesktop
//! do; on Linux so are other Discord clients', whose sound is a call too, which
//! a stream would echo back. Windows can leave out only what Icebreak's own
//! processes play, so another Discord client's call reaches viewers there.
//! [`crate::audio_io::others`] hears the applications.
//! Watching: the streamer's Opus, decoded and played ([`Player`]).

use std::{
    collections::{HashMap, VecDeque},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use icebreak_discord_voice_net::{
    av_timing::StreamClocks,
    opus,
    stream_connection::{ReceivedSound, Sound, SoundSender},
    voice::Surplus,
};
use icebreak_model::voice::SoundStats;

use crate::audio_io::{Heard, LastingOutput, RATE};

const CHANNELS: usize = 2;
/// Samples of every channel in one 20 ms frame.
const FRAME: usize = RATE as usize / 50 * CHANNELS;
/// An application's sound joins the mix once this much waits, which
/// absorbs the system delivering it in chunks.
const PRIMED: usize = FRAME * 2;
/// The most kept for an application; older sound is dropped, so clock
/// drift never grows into delay.
const BACKLOG: usize = FRAME * 10;
/// What Discord's client gives a stream's sound.
const BITRATE: i32 = 64_000;
/// Where a mixed sample starts bending towards full scale rather than
/// flat-topping, in sample values. Under it every sample is mixed as it came:
/// an application playing quietly is never made quieter for the company it
/// keeps, and one whose sound stays under it sounds exactly as it played. No
/// curve can be the identity all the way to full scale and still round the
/// corner there, so the bend starts a little under it; a single application at
/// full scale gives up 0.45 dB, which is under the step an ear hears as a
/// change in loudness.
const KNEE: f32 = 0.9;
/// The room a sample over [`KNEE`] has to bend in, up to full scale.
const BEND: f32 = 1.0 - KNEE;

#[cfg(all(test, windows))]
#[path = "stream_audio/windows_tests.rs"]
mod windows_tests;

mod player;
#[cfg(test)]
mod tests;

pub use player::Player;

/// Whether an application, by its name or program, is Icebreak or a Discord
/// client, whose sound is a call or a stream: Icebreak's other workers, such as
/// one playing a watched stream, and Discord's own client and those built
/// on it.
fn is_discord_client(name: &str) -> bool {
    if name == "Icebreak" {
        return true;
    }
    let name = name.to_lowercase();
    [
        "discord", "vesktop", "equibop", "webcord", "legcord", "armcord",
    ]
    .iter()
    .any(|client| name.contains(client))
}

/// Applications currently playing on Linux, excluding the call.
pub fn playback_apps() -> Vec<icebreak_model::voice::PlaybackApp> {
    crate::audio_io::playback_apps(is_discord_client)
}

/// One application's sound, waiting to be mixed.
#[derive(Default)]
struct Input {
    samples: VecDeque<f32>,
    primed: bool,
    /// The process playing it, when the system says.
    process: Option<u32>,
}

impl Input {
    /// Adds sound to the backlog, keeping only the newest [`BACKLOG`]
    /// samples: the oldest go first, so a long callback's chunk needs no more
    /// room than its last [`BACKLOG`] samples ever take. How many went.
    fn push(&mut self, samples: impl IntoIterator<Item = f32>) -> u64 {
        // A driver that lost its place can hand over a number that isn't
        // one, and the mix would carry it: a clamp returns a NaN as it
        // came, and Opus has no way to answer for it. Silence costs one
        // sample of one application, which the rest of the frame covers.
        let sanitize = |sample: f32| if sample.is_finite() { sample } else { 0.0 };
        let iter = samples.into_iter();
        if let (lower, Some(upper)) = iter.size_hint()
            && lower == upper
        {
            if lower == 0 {
                return 0;
            }
            if lower >= BACKLOG {
                let skip = lower - BACKLOG;
                let dropped = (self.samples.len() + skip) as u64;
                self.samples.clear();
                self.samples.extend(iter.skip(skip).map(sanitize));
                return dropped;
            }
            let drop = (self.samples.len() + lower).saturating_sub(BACKLOG);
            if drop > 0 {
                self.samples.drain(..drop);
            }
            self.samples.extend(iter.map(sanitize));
            return drop as u64;
        }
        let mut dropped = 0;
        for sample in iter {
            let sample = sanitize(sample);
            if self.samples.len() >= BACKLOG {
                self.samples.pop_front();
                dropped += 1;
            }
            self.samples.push_back(sample);
        }
        dropped
    }
}

/// Each monitored application's sound, by the system's number for it.
type Inputs = Arc<Mutex<HashMap<u32, Input>>>;

/// A mixed sample, bent rather than clipped at full scale: up to [`KNEE`]
/// exactly as it summed, and above it towards full scale without reaching it.
/// The bend is what several loud applications adding up need, since their sum
/// would otherwise flat-top at the first sample past full scale and tear the
/// sound; 1.4 comes out at 0.98 of full scale instead. Slope is one where the
/// bend starts, so nothing jumps where it begins, and the curve carries
/// nothing from frame to frame: a loud passage can't pull down the sound after
/// it, and the bend is not a gain heard as the mix pumping.
fn bend(sample: f32) -> f32 {
    let over = (sample.abs() - KNEE) / BEND;
    if over <= 0.0 {
        return sample;
    }
    // The one over one plus it, written so a sum that overflowed to infinity
    // still lands on full scale rather than on a NaN.
    let eased = 1.0 - 1.0 / (1.0 + over);
    (KNEE + BEND * eased).copysign(sample)
}

/// Mixes the next frame from every application with enough waiting into
/// `out`, interleaved stereo. False when none had any, so nothing plays.
fn mix(inputs: &mut HashMap<u32, Input>, out: &mut [f32]) -> bool {
    out.fill(0.0);
    let mut heard = false;
    for input in inputs.values_mut() {
        input.primed |= input.samples.len() >= PRIMED;
        if !input.primed {
            continue;
        }
        heard = true;
        let taken = input.samples.len().min(out.len());
        for (mixed, sample) in out.iter_mut().zip(input.samples.drain(..taken)) {
            *mixed += sample;
        }
        // Ran dry: wait to fill up again rather than crackle.
        input.primed = taken == out.len();
    }
    if heard {
        for sample in out.iter_mut() {
            *sample = bend(*sample);
        }
    }
    heard
}

/// Hears the other applications into `inputs` until `stop`.
fn listen(
    inputs: Inputs,
    dropped: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    audio: icebreak_model::voice::StreamAudio,
) -> Result<JoinHandle<()>> {
    let heard = move |heard: Heard<'_>| {
        let mut inputs = inputs
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match heard {
            Heard::Started { source, process } => {
                inputs.insert(
                    source,
                    Input {
                        process,
                        ..Input::default()
                    },
                );
            }
            Heard::Samples { source, samples } => {
                if let Some(input) = inputs.get_mut(&source) {
                    dropped.fetch_add(input.push(samples.iter().copied()), Ordering::Relaxed);
                }
            }
            Heard::Stopped { source } => {
                if let Some(forgotten) = inputs.remove(&source) {
                    tracing::debug!(
                        process = ?forgotten.process,
                        "stopped capturing an application's sound"
                    );
                }
            }
        }
    };
    match audio {
        icebreak_model::voice::StreamAudio::All => {
            crate::audio_io::others(None, is_discord_client, heard, stop)
        }
        icebreak_model::voice::StreamAudio::Playback(app) => {
            crate::audio_io::others(Some(app), is_discord_client, heard, stop)
        }
        icebreak_model::voice::StreamAudio::Window(window) => {
            crate::audio_io::window_audio(window, heard, stop)
        }
        icebreak_model::voice::StreamAudio::Off => anyhow::bail!("stream audio is disabled"),
    }
}

/// Captures and sends the stream's sound until dropped.
pub struct Capture {
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
    inputs: Inputs,
    /// Samples of every channel dropped, here or at the connection.
    dropped: Arc<AtomicU64>,
}

impl Capture {
    /// Starts capturing other applications' sound and sending it as Opus.
    pub fn start(sound: SoundSender, audio: icebreak_model::voice::StreamAudio) -> Result<Self> {
        let inputs = Inputs::default();
        let stop = Arc::new(AtomicBool::new(false));
        let mut encoder = opus::Encoder::new(2, opus::Application::Audio, BITRATE)?;
        let dropped = Arc::new(AtomicU64::new(0));
        let capture = listen(inputs.clone(), dropped.clone(), stop.clone(), audio)?;
        let stopping = stop.clone();
        let mut capture = Self {
            stop,
            threads: vec![capture],
            inputs: inputs.clone(),
            dropped: dropped.clone(),
        };
        let mixer = std::thread::Builder::new()
            .name("icebreak-stream-sound".into())
            .spawn(move || {
                let mut frame = vec![0.0; FRAME];
                let mut opus = vec![0; 4000];
                let mut timestamp: u32 = rand::random();
                let started = Instant::now();
                let mut tick = 0u32;
                while !stopping.load(Ordering::Relaxed) {
                    tick += 1;
                    let due = started + Duration::from_millis(20) * tick;
                    if let Some(wait) = due.checked_duration_since(Instant::now()) {
                        std::thread::sleep(wait);
                    }
                    let heard = mix(
                        &mut inputs
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner()),
                        &mut frame,
                    );
                    if heard {
                        match encoder.encode_float(&frame, &mut opus) {
                            Ok(size) => {
                                let sent = sound.send(Sound {
                                    opus: opus[..size].to_vec(),
                                    timestamp,
                                });
                                if !sent {
                                    dropped.fetch_add(FRAME as u64, Ordering::Relaxed);
                                }
                            }
                            Err(error) => {
                                tracing::warn!(%error, "could not encode the stream's sound");
                            }
                        }
                    }
                    timestamp = timestamp.wrapping_add((FRAME / CHANNELS) as u32);
                }
            })
            .context("could not start mixing the stream's sound")?;
        capture.threads.push(mixer);
        Ok(capture)
    }
}

impl Capture {
    /// The sound waiting and dropped, for the call's details.
    pub fn levels(&self) -> SoundStats {
        let waiting = self
            .inputs
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .values()
            .map(|input| input.samples.len())
            .max()
            .unwrap_or_default();
        stats(waiting, self.dropped.load(Ordering::Relaxed))
    }
}

fn stats(waiting: usize, dropped: u64) -> SoundStats {
    let millisecond = u64::from(RATE / 1000) * CHANNELS as u64;
    SoundStats {
        waiting_ms: (waiting as u64 / millisecond) as u32,
        dropped_ms: dropped / millisecond,
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

/// How loud a watched stream plays, which Icebreak can change while it does.
#[derive(Debug)]
pub struct Volume(std::sync::atomic::AtomicU32);

impl Volume {
    pub fn new(volume: f32) -> Self {
        Self(std::sync::atomic::AtomicU32::new(volume.to_bits()))
    }

    pub fn set(&self, volume: f32) {
        self.0.store(volume.to_bits(), Ordering::Relaxed);
    }

    pub fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }
}

/// Sets `pcm` to `volume`, clipping at full scale.
fn scale(pcm: &mut [i16], volume: f32) {
    if volume == 1.0 {
        return;
    }
    for sample in pcm {
        *sample = (f32::from(*sample) * volume)
            .round()
            .clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16;
    }
}
