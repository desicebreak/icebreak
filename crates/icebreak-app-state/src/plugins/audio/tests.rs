//! Tests of decoding, playing and speaking.

use super::*;

/// A WAV file of `samples` mono frames at `rate`.
fn wav_of(samples: &[i16], rate: u32) -> Vec<u8> {
    let mut pcm = Vec::new();
    for sample in samples {
        pcm.extend_from_slice(&sample.to_le_bytes());
    }
    let mut file = Vec::new();
    file.extend_from_slice(b"RIFF");
    file.extend_from_slice(&(36 + pcm.len() as u32).to_le_bytes());
    file.extend_from_slice(b"WAVEfmt ");
    file.extend_from_slice(&16u32.to_le_bytes());
    file.extend_from_slice(&1u16.to_le_bytes());
    file.extend_from_slice(&1u16.to_le_bytes());
    file.extend_from_slice(&rate.to_le_bytes());
    file.extend_from_slice(&(rate * 2).to_le_bytes());
    file.extend_from_slice(&2u16.to_le_bytes());
    file.extend_from_slice(&16u16.to_le_bytes());
    file.extend_from_slice(b"data");
    file.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
    file.extend_from_slice(&pcm);
    file
}

#[test]
fn a_header_that_would_take_forever_to_decode_is_refused() {
    let samples = [0i16; 16];
    for rate in [1, 7_999, 192_001] {
        assert!(decode(&wav_of(&samples, rate)).is_err(), "{rate} Hz");
    }
    let mut many = wav_of(&samples, 48_000);
    // The channel count, two bytes after the format tag.
    many[22..24].copy_from_slice(&65_535u16.to_le_bytes());
    assert!(decode(&many).is_err(), "65,535 channels");
}

#[test]
fn a_plugins_wav_becomes_what_the_speakers_take() {
    // A tenth of a second of 48 kHz mono, so the rate needs no change.
    let samples: Vec<i16> = (0..4_800).map(|at| (at % 100) as i16).collect();
    let decoded = decode(&wav_of(&samples, 48_000)).expect("a WAV file");
    assert_eq!(decoded.len(), 4_800 * 2, "stereo frames");
    assert!(decoded.iter().any(|sample| *sample != 0));
}

#[test]
fn another_rate_is_moved_to_the_speakers_own() {
    let samples: Vec<i16> = vec![1_000; 2_400];
    let decoded = decode(&wav_of(&samples, 24_000)).expect("a WAV file");
    assert_eq!(decoded.len(), 4_800 * 2, "twice as many frames");
}

#[test]
fn a_long_sound_is_cut_where_the_cap_is() {
    let samples = vec![100i16; 48_000 * 30];
    let decoded = decode(&wav_of(&samples, 48_000)).expect("a WAV file");
    assert_eq!(decoded.len(), LONGEST_SECONDS * RATE as usize * 2);
}

#[test]
fn what_is_not_a_sound_is_refused() {
    assert!(decode(b"not a sound").is_err());
    assert!(decode(b"RIFF....WAVE").is_err());
    assert!(decode(&wav_of(&[], 48_000)).is_err(), "no sound in it");
    assert!(speak("   ", &Voice::default()).is_err());
    assert!(speak(&"a".repeat(MAX_SPEECH_CHARS + 1), &Voice::default()).is_err());
    let odd = Voice {
        name: Some("en; rm -rf".into()),
        ..Voice::default()
    };
    assert!(
        speak("hi", &odd).is_err(),
        "a voice is a name and never a command"
    );
    let paced = Voice {
        rate: Some(900),
        volume: Some(250),
        ..Voice::default()
    };
    assert_eq!((paced.rate(), paced.volume()), (Some(200), Some(100)));
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../testing/fixtures/keyboard-sounds")
            .join(name),
    )
    .unwrap()
}

/// A short WAV no other test plays, so the cache's counts are this
/// test's own.
fn unique_wav(seed: i16) -> Vec<u8> {
    let samples: Vec<i16> = (0..960).map(|at| (at as i16).wrapping_mul(seed)).collect();
    wav_of(&samples, 48_000)
}

/// The OperaGX pack is 24-bit PCM at 44.1 kHz stereo: read, moved to
/// 48 kHz, its two sides kept.
#[test]
fn the_operagx_packs_24_bit_wav_files_play() {
    for (name, frames) in [
        ("operagx-click1.wav", 1_490),
        ("operagx-backspace.wav", 1_272),
    ] {
        let decoded = decode(&fixture(name)).unwrap_or_else(|error| panic!("{name}: {error:#}"));
        let expected = frames * 48_000 / 44_100;
        assert!(
            (decoded.len() / 2).abs_diff(expected) <= 1,
            "{name}: {} frames, {expected} expected",
            decoded.len() / 2
        );
        let peak = decoded
            .iter()
            .map(|sample| sample.unsigned_abs())
            .max()
            .unwrap();
        // The clicks peak at -28 and -22 dB: quiet, and not silence.
        assert!(peak > 800, "{name} peaks at {peak}");
        assert!(
            decoded
                .as_chunks::<2>()
                .0
                .iter()
                .any(|[left, right]| left != right),
            "{name} stays stereo"
        );
    }
}

/// The osu! pack's MP3s carry a LAME tag of 576 samples of encoder
/// delay and some padding. A browser (and FFmpeg) drops those and the
/// decoder's own 529, so the key's attack is the sound's first
/// millisecond, not its 25th; Icebreak plays the same samples.
#[cfg(feature = "discord")]
#[test]
fn the_osu_packs_mp3_is_trimmed_as_a_browser_trims_it() {
    // 29 frames of 1,152 samples, less 576 + 529 at the start and 614 at
    // the end: 32,218 at 44.1 kHz, 35,067 at 48 kHz.
    for (name, frames) in [
        ("osu-key-press-1.mp3", 32_218),
        ("osu-key-delete.mp3", 11_728),
    ] {
        let decoded = decode(&fixture(name)).unwrap();
        let expected = frames * 48_000 / 44_100;
        assert!(
            (decoded.len() / 2).abs_diff(expected) <= 2,
            "{name}: {} frames, {expected} expected",
            decoded.len() / 2
        );
        let first = decoded
            .iter()
            .position(|sample| sample.unsigned_abs() > 100);
        assert!(
            first.is_some_and(|at| at / 2 < 48),
            "{name}: first sound at frame {:?}",
            first.map(|at| at / 2)
        );
    }
}

#[test]
fn the_same_file_is_decoded_once() {
    let data = unique_wav(7);
    let first = decoded(&data).unwrap();
    let again = decoded(&data).unwrap();
    assert!(
        Arc::ptr_eq(&first, &again),
        "the second play is a cache hit"
    );
    // A load of the same bytes finds the same samples too.
    let loaded = load("com.example.once", &data).unwrap();
    let hash = named(&loaded.sound).unwrap();
    assert!(Arc::ptr_eq(&cache().kept[&hash].samples, &first));
    forget("com.example.once");
}

#[test]
fn a_loaded_sound_plays_by_name_for_the_plugin_that_loaded_it() {
    let data = unique_wav(11);
    let loaded = load("com.example.keys", &data).unwrap();
    assert_eq!(loaded.sound.len(), 64);
    assert_eq!(loaded.duration_ms, 20, "960 frames at 48 kHz");
    play_loaded("com.example.keys", &loaded.sound, Some(50)).unwrap();
    assert!(play_loaded("com.example.other", &loaded.sound, None).is_err());
    assert!(play_loaded("com.example.keys", "not a name", None).is_err());
    forget("com.example.keys");
    assert!(
        play_loaded("com.example.keys", &loaded.sound, None).is_err(),
        "a plugin that stopped let its sounds go"
    );
}

/// A browser plays every `Audio` it is asked to: a burst of key presses
/// is never refused.
#[test]
fn rapid_plays_are_never_refused() {
    let data = fixture("operagx-click1.wav");
    let loaded = load("com.example.rapid", &data).unwrap();
    for _ in 0..200 {
        play("com.example.rapid", &data, Some(100)).unwrap();
        play_loaded("com.example.rapid", &loaded.sound, Some(100)).unwrap();
    }
    forget("com.example.rapid");
}

#[test]
fn a_plugin_past_its_loaded_bytes_lets_its_least_lately_played_go() {
    let mut cache = Cache::default();
    let big = |fill: i16| -> Arc<[i16]> { vec![fill; (9 << 20) / 2].into() };
    for at in 0..4u8 {
        let used = cache.tick();
        cache.kept.insert(
            [at; 32],
            Kept {
                samples: big(i16::from(at)),
                loaded_by: vec!["p".into()],
                used,
            },
        );
    }
    cache.trim();
    assert!(
        cache.kept[&[0; 32]].loaded_by.is_empty(),
        "the oldest let go"
    );
    assert!((1..4).all(|at| cache.kept[&[at; 32]].loaded_by == ["p"]));
    assert_eq!(
        cache.kept.len(),
        4,
        "still kept, as a sound no plugin loaded"
    );
}

/// Measures, on a private PulseAudio of one null sink, the time from a
/// play call to the first sound heard on that sink's monitor.
#[test]
#[ignore = "needs ICEBREAK_TEST_AUDIO and a private PulseAudio whose default source is a null sink's monitor"]
fn latency_from_the_call_to_the_first_sound_heard() {
    use std::time::{Duration, Instant};
    let files: Vec<(String, Vec<u8>)> = std::env::var("ICEBREAK_LATENCY_FILES")
        .expect("ICEBREAK_LATENCY_FILES")
        .split(',')
        .map(|path| (path.to_owned(), std::fs::read(path).unwrap()))
        .collect();
    let onsets = std::sync::Arc::new(std::sync::Mutex::new(Vec::<Instant>::new()));
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let reader = {
        let (onsets, stop) = (onsets.clone(), stop.clone());
        std::thread::spawn(move || {
            let block = RATE as usize / 200;
            let mut input = icebreak_audio::audio_io::Input::<i16>::open(
                None,
                "Latency",
                RATE,
                1,
                Duration::from_millis(5),
            )
            .unwrap();
            let mut samples = vec![0i16; block];
            let mut quiet = usize::MAX;
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                input.read(&mut samples).unwrap();
                let now = Instant::now();
                for (index, sample) in samples.iter().enumerate() {
                    if sample.unsigned_abs() > 100 {
                        if quiet > RATE as usize / 20 {
                            let after = (block - index) as f64 / f64::from(RATE);
                            onsets
                                .lock()
                                .unwrap()
                                .push(now - Duration::from_secs_f64(after));
                        }
                        quiet = 0;
                    } else {
                        quiet = quiet.saturating_add(1);
                    }
                }
            }
        })
    };
    std::thread::sleep(Duration::from_millis(500));
    for (name, data) in &files {
        let mut each = Vec::new();
        for _ in 0..8 {
            let called = Instant::now();
            press(data.clone());
            std::thread::sleep(Duration::from_millis(1_500));
            let heard = onsets
                .lock()
                .unwrap()
                .iter()
                .copied()
                .find(|onset| *onset >= called);
            each.push(heard.map(|heard| (heard - called).as_secs_f64() * 1000.0));
        }
        eprintln!("LATENCY {name}: {each:.1?}");
    }
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    reader.join().unwrap();
}

/// One play call, as a plugin's makes it.
fn press(data: Vec<u8>) {
    play("latency", &data, Some(100)).unwrap();
}
