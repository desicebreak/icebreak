//! How late a stream's sound is heard on a sound server, measured: the
//! player plays a paced tone into a null sink, whose monitor is recorded, so
//! the delay the player reports is checked against what came out, and a gap
//! or a click in it is counted.
//!
//! Run by hand with a private PulseAudio or PipeWire whose default sink is a
//! null sink named `icebreak_frameworks`, never a real one:
//!
//! ```text
//! ICEBREAK_TEST_AUDIO=1 cargo test --profile fast -p icebreak-audio \
//!     --features discord a_streams_sound_delay -- --ignored --nocapture
//! ```
//!
//! `ICEBREAK_PROBE_SECONDS` (20), `ICEBREAK_PROBE_JITTER` (0, milliseconds
//! each packet may be held back) and `ICEBREAK_PROBE_STALL` (0, milliseconds
//! the sender stops for every ten seconds) shape the stream.

use icebreak_discord_voice_net::rtp::SenderReport;
use libpulse_binding::{
    def::BufferAttr,
    sample::{Format, Spec},
    stream::Direction,
};
use libpulse_simple_binding::Simple;
use rand::{RngExt, SeedableRng, rngs::StdRng};

use super::*;

const SOUND: u32 = 7;
const PICTURE: u32 = 8;
/// A frame this often is loud, to find in the recording.
const MARKED: u64 = 100;
/// The recording's samples are heard past this as a marked frame.
const LOUD: i16 = 16_000;

fn number(name: &str, or: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(or)
}

/// The monitor's samples, and when each chunk of them was captured.
struct Recording {
    samples: Vec<i16>,
    /// When the first sample was captured.
    first: Instant,
}

fn record(stop: Arc<AtomicBool>) -> JoinHandle<Recording> {
    let spec = Spec {
        format: Format::S16NE,
        channels: 1,
        rate: RATE,
    };
    let attributes = BufferAttr {
        maxlength: u32::MAX,
        tlength: u32::MAX,
        prebuf: u32::MAX,
        minreq: u32::MAX,
        fragsize: RATE / 200 * 2,
    };
    let stream = Simple::new(
        None,
        "Probe",
        Direction::Record,
        Some("icebreak_frameworks.monitor"),
        "Monitor",
        &spec,
        None,
        Some(&attributes),
    )
    .expect("the null sink's monitor");
    std::thread::spawn(move || {
        let mut samples = Vec::new();
        // Each chunk's capture time, as if the first: their least is the
        // one with the least waiting in it.
        let mut firsts = Vec::new();
        let mut chunk = vec![0u8; RATE as usize / 200 * 2];
        while !stop.load(Ordering::Relaxed) {
            stream.read(&mut chunk).expect("recording");
            let read = Instant::now();
            let waiting = stream.get_latency().map_or(0, |latency| latency.0);
            let (pairs, _) = chunk.as_chunks::<2>();
            samples.extend(pairs.iter().map(|&pair| i16::from_ne_bytes(pair)));
            let before = Duration::from_micros(samples.len() as u64 * 1_000_000 / u64::from(RATE));
            firsts.push(read - before - Duration::from_micros(waiting));
        }
        firsts.sort();
        let first = firsts[firsts.len() / 2];
        Recording { samples, first }
    })
}

fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len().max(1) as f64
}

fn spread(values: &[f64]) -> String {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let at = |part: f64| {
        sorted
            .get(((sorted.len().saturating_sub(1)) as f64 * part) as usize)
            .copied()
            .unwrap_or(f64::NAN)
    };
    format!(
        "mean {:.0}, median {:.0}, 95% {:.0}, max {:.0} ms",
        mean(values),
        at(0.5),
        at(0.95),
        at(1.0)
    )
}

#[test]
#[ignore = "needs ICEBREAK_TEST_AUDIO and a private sound server with a null sink"]
fn a_streams_sound_delay() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter("icebreak_audio=debug")
        .with_test_writer()
        .try_init();
    let seconds = number("ICEBREAK_PROBE_SECONDS", 20);
    let jitter = number("ICEBREAK_PROBE_JITTER", 0);
    let stall = number("ICEBREAK_PROBE_STALL", 0);

    let stop = Arc::new(AtomicBool::new(false));
    let recording = record(stop.clone());
    let (sounds, heard) = mpsc::sync_channel(256);
    let clocks = Arc::new(StreamClocks::default());
    let player = Player::start(
        heard,
        None,
        Arc::new(AtomicBool::new(true)),
        Arc::new(Volume::new(1.0)),
        clocks.clone(),
    )
    .unwrap();

    let began = Instant::now();
    let report = |now: Instant| {
        let micros = now.duration_since(began).as_micros() as u64;
        // NTP's 32.32 fixed point.
        let ntp = (1 << 32) + (micros << 32) / 1_000_000;
        for (ssrc, rate) in [(SOUND, 48_000), (PICTURE, 90_000)] {
            let rtp = (micros * rate / 1_000_000) as u32;
            clocks.report(SenderReport { ssrc, ntp, rtp }, now);
        }
    };
    let measured = Arc::new(Mutex::new(Vec::new()));
    let sampler = {
        let (clocks, measured, stop) = (clocks.clone(), measured.clone(), stop.clone());
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(100));
                let now = Instant::now();
                let rtp =
                    (now.duration_since(began).as_micros() as u64 * 90_000 / 1_000_000) as u32;
                if now.duration_since(began) > Duration::from_secs(3)
                    && let Some(skew) = clocks.skew(PICTURE, rtp, now)
                {
                    measured.lock().unwrap().push(skew as f64 / 1000.0);
                }
            }
        })
    };

    // The sender: each frame of 20 ms goes once it's over, held back by the
    // link's jitter. They're encoded in the order they were captured.
    let mut encoder = music();
    let mut random = StdRng::seed_from_u64(1);
    let frames = seconds * 50;
    let encoded: Vec<Vec<u8>> = (0..frames)
        .map(|frame| {
            let loud = frame % MARKED == MARKED / 2;
            let pcm: Vec<f32> = (0..FRAME)
                .map(|sample| {
                    let when = (frame as usize * SAMPLES + sample / CHANNELS) as f32;
                    let tone = (when * 300.0 * std::f32::consts::TAU / RATE as f32).sin();
                    tone * if loud { 0.9 } else { 0.12 }
                })
                .collect();
            let mut opus = vec![0; 4000];
            let length = encoder.encode_float(&pcm, &mut opus).unwrap();
            opus.truncate(length);
            opus
        })
        .collect();
    let mut sending: Vec<(Duration, u64)> = (0..frames)
        .map(|frame| {
            let over = Duration::from_millis(20 * (frame + 1));
            let held = Duration::from_millis(random.random_range(0..=jitter));
            let mut sent = over + held;
            let into = sent.as_millis() as u64 % 10_000;
            if into >= 5_000 && into < 5_000 + stall {
                sent += Duration::from_millis(5_000 + stall - into);
            }
            (sent, frame)
        })
        .collect();
    sending.sort();
    let mut reported = began;
    report(began);
    for (at, frame) in sending {
        std::thread::sleep((began + at).saturating_duration_since(Instant::now()));
        let now = Instant::now();
        if now.duration_since(reported) >= Duration::from_secs(1) {
            report(now);
            reported = now;
        }
        let opus = encoded[frame as usize].clone();
        let timestamp = (frame as usize * SAMPLES) as u32;
        let _ = sounds.send(sound(frame as u16, timestamp, SOUND, opus, now));
    }
    std::thread::sleep(Duration::from_millis(100));
    stop.store(true, Ordering::Relaxed);
    sampler.join().unwrap();
    drop(player);
    let recording = recording.join().unwrap();

    let at = |sample: usize| {
        recording.first + Duration::from_micros(sample as u64 * 1_000_000 / u64::from(RATE))
    };
    // Where each marked frame came out, against when it was captured.
    let mut out = Vec::new();
    let mut quiet_until = 0;
    for (sample, value) in recording.samples.iter().enumerate() {
        if sample < quiet_until || value.saturating_abs() < LOUD {
            continue;
        }
        quiet_until = sample + RATE as usize;
        let since = at(sample).saturating_duration_since(began).as_secs_f64() * 1000.0;
        // The latest marked frame captured before this.
        let marks = ((since - 20.0 * (MARKED / 2) as f64) / (20.0 * MARKED as f64)).floor();
        if marks >= 0.0 && since > 3_000.0 {
            let captured = 20.0 * (marks * MARKED as f64 + (MARKED / 2) as f64);
            out.push(since - captured);
        }
    }
    // Gaps and clicks from the third second to the last: an underrun or a
    // hole leaves silence, a splice leaves a step.
    let from = recording
        .samples
        .len()
        .min(3 * RATE as usize + at(0).duration_since(began.min(at(0))).as_secs() as usize);
    let to = (((seconds - 1) * u64::from(RATE)) as usize).min(recording.samples.len());
    let (mut silent, mut silence, mut clicks) = (0usize, 0usize, 0);
    // The second each gap starts at.
    let mut gaps = Vec::new();
    for (sample, pair) in recording.samples[from..to].windows(2).enumerate() {
        if pair[1].saturating_abs() < 150 {
            silent += 1;
            if silent == RATE as usize / 400 {
                gaps.push((from + sample) as u64 / u64::from(RATE));
                silence += silent;
            } else if silent > RATE as usize / 400 {
                silence += 1;
            }
        } else {
            silent = 0;
        }
        if (i32::from(pair[1]) - i32::from(pair[0])).abs() > 3_000 {
            clicks += 1;
        }
    }
    println!("jitter {jitter} ms, stall {stall} ms, {seconds} s");
    println!(
        "picture ahead of sound, as the player says: {}",
        spread(&measured.lock().unwrap())
    );
    println!("captured to heard, from the recording: {}", spread(&out));
    println!(
        "in the recording: {} gaps ({} ms silent), {clicks} steps; gaps at {gaps:?} s",
        gaps.len(),
        silence * 1000 / RATE as usize
    );
}
