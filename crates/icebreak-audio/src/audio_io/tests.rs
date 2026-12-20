//! Tests of the sound devices, and of what sits between them and the callers.

use super::*;

#[test]
fn the_priority_switch_names_threads() {
    for unset in [None, Some(""), Some("0")] {
        assert!(!priority_off(unset, "call"));
    }
    assert!(priority_off(Some("1"), "speakers"));
    assert!(priority_off(Some("all"), "call"));
    assert!(priority_off(Some("call"), "call"));
    assert!(!priority_off(Some("call"), "speakers"));
    assert!(priority_off(Some("call, speakers"), "speakers"));
}

#[test]
fn formats_count_their_bytes() {
    let stereo = Format::of::<i16>(RATE, 2);
    assert_eq!(stereo.frame_bytes(), 4);
    assert_eq!(stereo.bytes(Duration::from_millis(60)), 11_520);
    let video = Format::of::<f32>(RATE, 2);
    assert_eq!(video.bytes(Duration::from_millis(100)), 38_400);
    let meter = Format::of::<i16>(16_000, 1);
    assert_eq!(meter.bytes(Duration::from_millis(20)), 640);
}

/// Plays a tone on the default speakers and hears it on the default
/// microphone, which must be what the speakers play, as on a private
/// PulseAudio whose only devices are null sinks.
#[test]
#[ignore = "needs ICEBREAK_TEST_AUDIO and a sound server whose default input hears its default output"]
fn hears_what_it_plays() {
    let block = RATE as usize / 100;
    let mut input =
        Input::<i16>::open(None, "Test input", RATE, 1, Duration::from_millis(10)).unwrap();
    // Hearing first, so the tone's start isn't lost to the input starting.
    let mut heard = vec![0i16; RATE as usize * 2];
    for chunk in heard[..RATE as usize * 3 / 10].chunks_mut(block) {
        input.read(chunk).unwrap();
    }
    let playing = std::thread::spawn(play_tone);
    for chunk in heard.chunks_mut(block) {
        input.read(chunk).unwrap();
    }
    playing.join().unwrap();
    let peak = heard
        .iter()
        .map(|sample| sample.unsigned_abs())
        .max()
        .unwrap();
    // A second of a 440 Hz tone crosses zero 880 times; silence doesn't.
    let crossings = heard
        .windows(2)
        .filter(|pair| (pair[0] < 0) != (pair[1] < 0))
        .count();
    let loud = |sample: &i16| sample.unsigned_abs() > 1000;
    let at = |index: Option<usize>| index.map(|index| index as f32 / RATE as f32);
    let (first, last) = (heard.iter().position(loud), heard.iter().rposition(loud));
    eprintln!(
        "peak {peak}, {crossings} zero crossings, heard from {:?} s to {:?} s",
        at(first),
        at(last)
    );
    assert!(peak > 6000, "heard too little: peak {peak}");
    assert!(
        (800..960).contains(&crossings),
        "not all of the tone: {crossings} crossings"
    );
}

/// Opens every microphone and speaker LiveKit lists by its id, and
/// reads and writes a little on each.
#[test]
#[ignore = "needs ICEBREAK_TEST_AUDIO and sound devices"]
fn opens_every_listed_device() {
    let icebreak_model::voice::Devices {
        microphones,
        speakers,
        ..
    } = crate::audio_io::listing::list_devices().unwrap();
    assert!(
        !microphones.is_empty() && !speakers.is_empty(),
        "no devices"
    );
    for microphone in &microphones {
        eprintln!("microphone {:?}: {}", microphone.name, microphone.id);
        let mut input = Input::<i16>::open(
            Some(&microphone.id),
            "Test input",
            RATE,
            1,
            Duration::from_millis(10),
        )
        .unwrap();
        input.read(&mut [0; RATE as usize / 100]).unwrap();
    }
    for speaker in &speakers {
        eprintln!("speakers {:?}: {}", speaker.name, speaker.id);
        let mut output = Output::<i16>::open(
            Some(&speaker.id),
            "Test silence",
            RATE,
            2,
            Some(Duration::from_millis(60)),
        )
        .unwrap();
        output.write(&[0; RATE as usize / 10 * 2]).unwrap();
        output.drain().unwrap();
    }
    let gone = if cfg!(windows) {
        "{0.0.0.00000000}.{00000000-0000-0000-0000-000000000000}"
    } else {
        "name:Unplugged speakers"
    };
    assert!(Output::<i16>::open(Some(gone), "Test", RATE, 2, None).is_err());
}

fn tone(at: usize) -> f32 {
    0.25 * (at as f32 * 440.0 * std::f32::consts::TAU / RATE as f32).sin()
}

/// Plays a second of a 440 Hz tone on the default speakers.
fn play_tone() {
    let mut output =
        Output::<f32>::open(None, "Test tone", RATE, 2, Some(Duration::from_millis(60))).unwrap();
    let mut frame = [0f32; RATE as usize / 50 * 2];
    for start in (0..RATE as usize).step_by(frame.len() / 2) {
        for (at, pair) in frame.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            pair.fill(tone(start + at));
        }
        output.write(&frame).unwrap();
    }
    output.drain().unwrap();
}

/// For [`hears_other_applications`], from another process.
#[test]
#[ignore = "plays a tone"]
fn plays_a_tone() {
    play_tone();
}

/// Hears a tone another process plays, and not one this process plays.
#[cfg(feature = "discord")]
#[test]
#[ignore = "needs ICEBREAK_TEST_AUDIO and a sound server that hears other applications"]
fn hears_other_applications() {
    use std::sync::{Mutex, atomic::Ordering};

    let heard = Arc::new(Mutex::new(Vec::<f32>::new()));
    let stop = Arc::new(AtomicBool::new(false));
    let into = heard.clone();
    let hearing = others(
        None,
        |_| false,
        move |heard| {
            if let Heard::Samples { samples, .. } = heard {
                into.lock().unwrap().extend_from_slice(samples);
            }
        },
        stop.clone(),
    )
    .unwrap();
    let loudest = |heard: &[f32]| {
        heard
            .iter()
            .fold(0f32, |peak, sample| peak.max(sample.abs()))
    };
    play_tone();
    std::thread::sleep(Duration::from_millis(300));
    let own = loudest(&std::mem::take(&mut *heard.lock().unwrap()));
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "audio_io::tests::plays_a_tone",
            "--exact",
            "--ignored",
            "--quiet",
        ])
        .stdout(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(child.success());
    std::thread::sleep(Duration::from_millis(300));
    stop.store(true, Ordering::Relaxed);
    hearing.join().unwrap();
    let other = heard.lock().unwrap().clone();
    let crossings = other
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| pair[0])
        .collect::<Vec<_>>()
        .windows(2)
        .filter(|pair| (pair[0] < 0.0) != (pair[1] < 0.0))
        .count();
    eprintln!(
        "own tone peak {own}, other's peak {}, {crossings} crossings in {} frames",
        loudest(&other),
        other.len() / 2
    );
    assert!(own < 0.01, "heard its own tone");
    assert!(loudest(&other) > 0.2, "didn't hear the other's tone");
    assert!((800..960).contains(&crossings), "not all of the tone");
}

#[test]
fn samples_are_their_bytes() {
    let samples = [1i16, -2];
    assert_eq!(
        bytes(&samples),
        [1i16.to_ne_bytes(), (-2i16).to_ne_bytes()].concat()
    );
    let mut floats = [0f32; 2];
    bytes_mut(&mut floats)[..4].copy_from_slice(&0.5f32.to_ne_bytes());
    assert_eq!(floats, [0.5, 0.0]);
}

/// What cpal lists, and that each of it opens by the id it is listed with.
#[test]
#[ignore = "needs ICEBREAK_TEST_AUDIO and sound devices"]
fn cpal_lists_devices_that_open_by_id() {
    let (microphones, speakers) = portable::list().unwrap();
    assert!(
        !microphones.is_empty() && !speakers.is_empty(),
        "no devices"
    );
    for microphone in &microphones {
        eprintln!("microphone {:?}: {}", microphone.name, microphone.id);
        let input = portable::Input::open(
            Some(&microphone.id),
            "Test input",
            Format::of::<i16>(RATE, 1),
            Duration::from_millis(10),
        )
        .unwrap();
        input.read(&mut [0; RATE as usize / 100 * 2]).unwrap();
    }
    for speaker in &speakers {
        eprintln!("speakers {:?}: {}", speaker.name, speaker.id);
        let format = Format::of::<i16>(RATE, 2);
        let output = portable::Output::open(
            Some(&speaker.id),
            "Test",
            format,
            Some(Duration::from_millis(60)),
        )
        .unwrap();
        output.write(&[0; RATE as usize / 10 * 4]).unwrap();
        output.drain().unwrap();
    }
    let gone = Some("name:Unplugged speakers");
    assert!(portable::Output::open(gone, "Test", Format::of::<i16>(RATE, 2), None).is_err());
    eprintln!(
        "endpoints: {:?} {:?}",
        portable::endpoint(None, true),
        portable::endpoint(None, false)
    );
}
