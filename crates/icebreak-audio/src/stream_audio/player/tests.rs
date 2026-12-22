//! The player's tests, with the playout driven by their own clock.

use super::*;

mod adapting;
mod clocks;
#[cfg(target_os = "linux")]
mod device;
mod ordering;
mod skipping;
mod timing;

/// What a stream's encoder gives its sound, as the tests' encoder does.
const BITRATE: i32 = 64_000;

/// Plays 400 ms of Opus silence on the default speakers, then ends with
/// the sound. With `ICEBREAK_TEST_AUDIO=1`, on a private PulseAudio.
#[cfg(target_os = "linux")]
#[test]
#[ignore]
fn plays_a_streams_sound_until_it_ends() {
    let (sounds, heard) = mpsc::sync_channel(32);
    let now = Instant::now();
    for sequence in 0..20u16 {
        let timestamp = u32::from(sequence) * SAMPLES as u32;
        let opus = vec![0xf8, 0xff, 0xfe];
        sounds
            .send(sound(sequence, timestamp, 7, opus, now))
            .unwrap();
    }
    drop(sounds);
    let started = Instant::now();
    let mut player = Player::start(
        heard,
        None,
        Arc::new(AtomicBool::new(true)),
        Arc::new(Volume::new(1.0)),
        Arc::default(),
    )
    .unwrap();
    player.thread.take().unwrap().join().unwrap();
    assert!(started.elapsed() < Duration::from_secs(3));
}

/// The player's turn that plays a frame that came, from the start of what
/// it decoded.
const PLAYING: Turn = Turn::Play {
    at: 0,
    samples: SAMPLES,
    of: Played::Frame,
};
/// The player's turn that makes up for a packet that didn't come.
const CONCEALED: Turn = Turn::Play {
    at: 0,
    samples: SAMPLES,
    of: Played::Concealed,
};
/// The player's turn that plays silence.
const SILENT: Turn = Turn::Play {
    at: 0,
    samples: SAMPLES,
    of: Played::Silence,
};

/// An encoder for a player's sound, as a stream's is sent: music mode.
fn music() -> opus::Encoder {
    opus::Encoder::new(CHANNELS as u16, opus::Application::Audio, BITRATE).unwrap()
}

/// One 20 ms frame of a tone, `at` frames in, encoded.
fn tone(encoder: &mut opus::Encoder, at: usize) -> Vec<u8> {
    let pcm: Vec<f32> = (0..FRAME)
        .map(|sample| {
            let when = (at * FRAME + sample) as f32;
            (when * 330.0 * std::f32::consts::TAU / RATE as f32).sin() * 0.5
        })
        .collect();
    let mut opus = vec![0; 4000];
    let length = encoder.encode_float(&pcm, &mut opus).unwrap();
    opus.truncate(length);
    opus
}

/// Opus frames of a tone, 20 ms each, in order.
fn tones(encoder: &mut opus::Encoder, count: usize) -> Vec<Vec<u8>> {
    (0..count).map(|at| tone(encoder, at)).collect()
}

/// One 60 ms frame of a tone, `at` frames in, encoded: what a music bot
/// passing a source's Opus through sends.
fn long(encoder: &mut opus::Encoder, at: usize) -> Vec<u8> {
    let pcm: Vec<f32> = (0..FRAME * 3)
        .map(|sample| {
            let when = (at * FRAME * 3 + sample) as f32;
            (when * 330.0 * std::f32::consts::TAU / RATE as f32).sin() * 0.25
        })
        .collect();
    let mut opus = vec![0; 4000];
    let length = encoder.encode_float(&pcm, &mut opus).unwrap();
    opus.truncate(length);
    opus
}

/// A frame as the connection hands it to a player.
fn sound(
    sequence: u16,
    timestamp: u32,
    ssrc: u32,
    opus: Vec<u8>,
    arrived: Instant,
) -> ReceivedSound {
    ReceivedSound {
        opus,
        sequence,
        timestamp,
        ssrc,
        arrived,
    }
}

/// Pushes `count` frames of a tone, from `sequence` on, in order.
fn push_tones(playout: &mut Playout, opus: &[Vec<u8>], first: u16, ssrc: u32, now: Instant) {
    for (at, frame) in opus.iter().enumerate() {
        let sequence = first.wrapping_add(at as u16);
        let timestamp = u32::from(sequence) * SAMPLES as u32;
        playout.push(sound(sequence, timestamp, ssrc, frame.clone(), now), now);
    }
}

/// Speakers a test plays into: every turn kept, and taken as long to play
/// as a device would, so the player runs on a clock of its own.
#[derive(Default)]
struct Recorded {
    /// Every turn written, in order.
    chunks: Arc<Mutex<Vec<Vec<i16>>>>,
    /// When the first one went out, which is when sound is heard.
    first: Arc<Mutex<Option<Instant>>>,
}

impl Recorded {
    fn lock(chunks: &Mutex<Vec<Vec<i16>>>) -> std::sync::MutexGuard<'_, Vec<Vec<i16>>> {
        chunks
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn written(&self) -> usize {
        Self::lock(&self.chunks).len()
    }
}

impl Speakers for Recorded {
    fn write(&mut self, samples: &[i16]) {
        self.first
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get_or_insert_with(Instant::now);
        Self::lock(&self.chunks).push(samples.to_vec());
        // The device paces the player through its buffer, so a turn here
        // takes as long as its sound would.
        std::thread::sleep(TURN);
    }
}
