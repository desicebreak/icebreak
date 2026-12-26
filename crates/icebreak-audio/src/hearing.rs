//! Hearing a call: mixes everyone into the speakers with the soundboard's
//! sounds, and notes who spoke. Discord voice's audio opens the devices and
//! feeds this ([`crate::discord_audio`]); the soundboard plays into it
//! ([`crate::soundboard`]).
use std::{
    cell::RefCell,
    collections::HashMap,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{SyncSender, TrySendError},
    },
    time::{Duration, Instant},
};

use icebreak_discord_voice_net::voice::{CHANNELS, FRAME, Listener};
use tokio::sync::mpsc::UnboundedSender;

/// Someone counts as speaking for this long after their last loud frame.
const SPEAKING_HOLD: Duration = Duration::from_millis(300);
/// Frames quieter than this, in RMS dBFS, don't count as speech.
pub const SPEAKING_FLOOR: f32 = -50.0;

/// Hears a Discord call: mixes everyone into the speakers, with the
/// soundboard's sounds, and notes who spoke.
pub struct Hearing {
    output: Mutex<Option<SyncSender<Vec<i16>>>>,
    deafened: AtomicBool,
    heard: Mutex<HashMap<u64, Instant>>,
    sounds: Mutex<Vec<Playing>>,
    ended: UnboundedSender<String>,
}

/// A soundboard sound playing: 48 kHz interleaved stereo, how far it has
/// played, and its own volume.
struct Playing {
    samples: Vec<i16>,
    at: usize,
    volume: f32,
}

/// Sounds playing at once at most; another stops the oldest.
const SOUNDS_AT_ONCE: usize = 8;

/// Cap on cached speaker gains per thread so long-lived threads stay bounded.
const GAIN_CACHE_MAX: usize = 256;

#[derive(Default)]
struct VoiceGainCache {
    entries: HashMap<u64, (u64, f32)>,
}

thread_local! {
    static VOICE_GAINS: RefCell<VoiceGainCache> = RefCell::new(VoiceGainCache::default());
}

impl Hearing {
    pub fn new(ended: UnboundedSender<String>) -> Self {
        Self {
            output: Mutex::default(),
            deafened: AtomicBool::new(false),
            heard: Mutex::default(),
            sounds: Mutex::default(),
            ended,
        }
    }

    pub fn set_output(&self, output: Option<SyncSender<Vec<i16>>>) {
        *self.output.lock().unwrap() = output;
    }

    /// Deafening stops the sounds playing, as in Discord.
    pub fn set_deafened(&self, deafened: bool) {
        self.deafened.store(deafened, Ordering::Relaxed);
        if deafened {
            self.sounds.lock().unwrap().clear();
        }
    }

    /// Plays a soundboard sound, 48 kHz interleaved stereo, at its own
    /// `volume` times the speakers'; not while deafened.
    pub fn play(&self, samples: Vec<i16>, volume: f32) {
        if self.deafened.load(Ordering::Relaxed) {
            return;
        }
        let mut sounds = self.sounds.lock().unwrap();
        if sounds.len() == SOUNDS_AT_ONCE {
            sounds.remove(0);
        }
        sounds.push(Playing {
            samples,
            at: 0,
            volume,
        });
    }

    /// The Discord users heard speaking just now.
    pub fn speaking(&self) -> Vec<u64> {
        let now = Instant::now();
        let mut heard = self.heard.lock().unwrap();
        heard.retain(|_, at| now.duration_since(*at) < SPEAKING_HOLD);
        heard.keys().copied().collect()
    }
}

impl Listener for Hearing {
    fn tick(&self, voices: &[(u64, &[i16])]) {
        let now = Instant::now();
        {
            let mut heard = self.heard.lock().unwrap();
            for (user, samples) in voices {
                if decibels(samples) > SPEAKING_FLOOR {
                    heard.insert(*user, now);
                }
            }
        }
        if self.deafened.load(Ordering::Relaxed) {
            return;
        }
        let mut speakers = self.output.lock().unwrap();
        let Some(output) = speakers.as_ref() else {
            return;
        };
        let version = crate::volume::version();
        let mut frame = spare_frame();
        let mut sounds = self.sounds.lock().unwrap();
        VOICE_GAINS.with(|cell| {
            let mut cache = cell.borrow_mut();
            let mut volume = |user: u64| -> f32 {
                if let Some(&(cached_version, gain)) = cache.entries.get(&user)
                    && cached_version == version
                {
                    return gain;
                }
                if cache.entries.len() >= GAIN_CACHE_MAX {
                    cache.entries.clear();
                }
                let gain = crate::volume::heard_u64(crate::volume::Kind::Voice, user);
                cache.entries.insert(user, (version, gain));
                gain
            };
            mix(
                voices,
                &mut volume,
                &mut sounds,
                crate::volume::speakers(),
                &mut frame,
            );
        });
        drop(sounds);
        // A full queue means the speakers are behind; dropping a frame keeps
        // the delay from growing.
        match output.try_send(frame) {
            Ok(()) => {}
            Err(TrySendError::Full(frame)) => recycle(frame),
            Err(TrySendError::Disconnected(frame)) => {
                // Said once: until there are speakers again, there's nothing
                // to mix for.
                tracing::warn!("Discord speakers stopped");
                recycle(frame);
                *speakers = None;
            }
        }
    }

    fn disconnected(&self, reason: &str) {
        let _ = self.ended.send(reason.to_owned());
    }

    /// The call's thread decodes and mixes everyone each 20 ms; held up,
    /// the speakers run dry.
    fn on_call_thread(&self) {
        crate::audio_io::raise_thread_priority("call");
    }
}

/// Samples in one 20 ms frame of the call, interleaved stereo.
const FRAME_SAMPLES: usize = FRAME * CHANNELS as usize;

/// Frames the speakers played come back here to be mixed into again, so a
/// call doesn't allocate one every 20 ms. The queues they pass through bound
/// how many there are.
static SPARE: Mutex<Vec<Vec<i16>>> = Mutex::new(Vec::new());
/// More than the queues hold, so none is dropped in a call.
const SPARE_MOST: usize = 16;

fn spare_frame() -> Vec<i16> {
    let spare = SPARE.lock().unwrap().pop();
    spare.unwrap_or_else(|| vec![0; FRAME_SAMPLES])
}

pub fn recycle(frame: Vec<i16>) {
    let mut spare = SPARE.lock().unwrap();
    if spare.len() < SPARE_MOST {
        spare.push(frame);
    }
}

/// Sums everyone's 20 ms of interleaved stereo into `out`, each at the volume
/// chosen for them, and the next 20 ms of each sound at its own volume times
/// the `speakers'`, clipping at full scale. Sounds that ended go.
fn mix(
    voices: &[(u64, &[i16])],
    mut volume: impl FnMut(u64) -> f32,
    sounds: &mut Vec<Playing>,
    speakers: f32,
    out: &mut [i16],
) {
    let mut sum = [0f32; FRAME_SAMPLES];
    for (user, samples) in voices {
        let gain = volume(*user);
        if gain == 0.0 {
            continue;
        }
        for (total, sample) in sum.iter_mut().zip(samples.iter()) {
            *total += f32::from(*sample) * gain;
        }
    }
    for sound in sounds.iter_mut() {
        let gain = sound.volume * speakers;
        let next = &sound.samples[sound.at.min(sound.samples.len())..];
        for (total, sample) in sum.iter_mut().zip(next) {
            *total += f32::from(*sample) * gain;
        }
        sound.at += FRAME_SAMPLES;
    }
    sounds.retain(|sound| sound.at < sound.samples.len());
    for (sample, total) in out.iter_mut().zip(sum) {
        *sample = total
            .round()
            .clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16;
    }
}

pub use crate::microphone::decibels;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixing_adds_voices_and_clips() {
        let loud = vec![30_000i16; FRAME * 2];
        let quiet = vec![100i16; FRAME * 2];
        let as_they_come = |_| 1.0;
        let mixed = |voices: &[(u64, &[i16])], volume: &dyn Fn(u64) -> f32| {
            let mut out = vec![1i16; FRAME * 2];
            mix(voices, volume, &mut Vec::new(), 1.0, &mut out);
            out
        };
        assert_eq!(
            mixed(&[(1, &loud), (2, &loud), (3, &quiet)], &as_they_come)[0],
            i16::MAX
        );
        assert_eq!(mixed(&[(3, &quiet)], &as_they_come)[0], 100);
        assert!(mixed(&[], &as_they_come).iter().all(|sample| *sample == 0));
        // Each voice at its own volume.
        let chosen = |user| if user == 3 { 1.5 } else { 0.0 };
        assert_eq!(mixed(&[(1, &loud), (3, &quiet)], &chosen)[0], 150);
    }

    #[test]
    fn sounds_play_into_the_mix_until_they_end() {
        // A sound a frame and a half long, at half its volume and the
        // speakers' half.
        let mut sounds = vec![Playing {
            samples: vec![4000; FRAME_SAMPLES * 3 / 2],
            at: 0,
            volume: 0.5,
        }];
        let quiet = vec![100i16; FRAME_SAMPLES];
        let mut out = vec![0i16; FRAME_SAMPLES];
        mix(&[(3, &quiet)], |_| 1.0, &mut sounds, 0.5, &mut out);
        assert!(out.iter().all(|sample| *sample == 1100));
        mix(&[], |_| 1.0, &mut sounds, 0.5, &mut out);
        assert_eq!(out[FRAME_SAMPLES / 2 - 1], 1000);
        assert_eq!(out[FRAME_SAMPLES / 2], 0);
        assert!(sounds.is_empty(), "the sound ended");
    }
}
