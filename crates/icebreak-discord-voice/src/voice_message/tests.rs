use super::*;

/// Speakers that keep what they're given, at once.
#[derive(Default)]
struct Kept(Vec<i16>);

impl Speakers for Kept {
    fn write(&mut self, samples: &[i16]) -> Result<()> {
        // As PulseAudio does.
        anyhow::ensure!(!samples.is_empty(), "Invalid argument");
        self.0.extend_from_slice(samples);
        Ok(())
    }

    fn latency(&self) -> Duration {
        Duration::ZERO
    }
}

fn normal() -> Tuning {
    Tuning::new(VoiceTuning::default())
}

/// How many times a second the left channel crosses zero: its pitch,
/// for a tone.
fn crossings(samples: &[i16]) -> f32 {
    let left: Vec<i16> = samples.iter().step_by(2).copied().collect();
    let crossed = left
        .windows(2)
        .filter(|pair| (pair[0] < 0) != (pair[1] < 0))
        .count();
    crossed as f32 / (left.len() as f32 / RATE as f32)
}

fn recording() -> Vec<u8> {
    std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../testing/fixtures/voice-tone.ogg"),
    )
    .unwrap()
}

#[test]
fn plays_a_recording_to_its_end_telling_how_far_it_got() {
    let (_control, controls) = mpsc::channel();
    let (reported, mut reports) = tokio::sync::mpsc::unbounded_channel();
    let mut speakers = Kept::default();
    assert!(
        play(
            &recording(),
            &mut speakers,
            &controls,
            &normal(),
            &reported,
            None
        )
        .unwrap()
    );
    // Two seconds of 48 kHz stereo.
    let seconds = speakers.0.len() as f32 / 2.0 / RATE as f32;
    assert!((seconds - 2.0).abs() < 0.1, "played {seconds} s");
    let reports: Vec<Report> = std::iter::from_fn(|| reports.try_recv().ok()).collect();
    assert_eq!(reports[0], Report::Loaded);
    let positions: Vec<u64> = reports[1..]
        .iter()
        .map(|report| match report {
            Report::Position(at) => *at,
            other => panic!("{other:?}"),
        })
        .collect();
    assert!(positions.len() >= 6, "{positions:?}");
    assert!(positions.is_sorted());
    assert!(*positions.last().unwrap() >= 1750, "{positions:?}");
}

#[test]
fn pauses_until_told_to_play_and_stops_once_dropped() {
    let (control, controls) = mpsc::channel();
    let (reported, mut reports) = tokio::sync::mpsc::unbounded_channel();
    // Paused before it starts, then played, it plays everything.
    control.send(Control::Play(false)).unwrap();
    control.send(Control::Play(true)).unwrap();
    let mut speakers = Kept::default();
    assert!(
        play(
            &recording(),
            &mut speakers,
            &controls,
            &normal(),
            &reported,
            None
        )
        .unwrap()
    );
    assert!(speakers.0.len() > RATE as usize * 3);
    let not_sound = play(
        b"not a sound",
        &mut Kept::default(),
        &controls,
        &normal(),
        &reported,
        None,
    );
    assert!(not_sound.is_err());
    while reports.try_recv().is_ok() {}

    // Paused at the start, it says where it waits; dropped, it plays
    // nothing more.
    control.send(Control::Play(false)).unwrap();
    let playing = std::thread::spawn(move || {
        let mut speakers = Kept::default();
        let ended = play(
            &recording(),
            &mut speakers,
            &controls,
            &normal(),
            &reported,
            None,
        )
        .unwrap();
        (ended, speakers.0.len())
    });
    assert_eq!(reports.blocking_recv(), Some(Report::Loaded));
    assert_eq!(reports.blocking_recv(), Some(Report::Position(0)));
    drop(control);
    assert_eq!(playing.join().unwrap(), (false, 0));
}

#[test]
fn moves_through_it_playing_or_paused() {
    let (control, controls) = mpsc::channel();
    let (reported, mut reports) = tokio::sync::mpsc::unbounded_channel();
    let mut whole = Kept::default();
    play(
        &recording(),
        &mut whole,
        &controls,
        &normal(),
        &reported,
        None,
    )
    .unwrap();
    while reports.try_recv().is_ok() {}
    let whole = whole.0.len() as f32 / 2.0 / RATE as f32;
    // Moved to 1.5 s as it starts, it plays what's after, and tells
    // times from there.
    control.send(Control::Move(1500)).unwrap();
    let mut speakers = Kept::default();
    assert!(
        play(
            &recording(),
            &mut speakers,
            &controls,
            &normal(),
            &reported,
            None
        )
        .unwrap()
    );
    let seconds = speakers.0.len() as f32 / 2.0 / RATE as f32;
    assert!(
        (seconds - (whole - 1.5)).abs() < 0.01,
        "played {seconds} of {whole} s"
    );
    let told: Vec<Report> = std::iter::from_fn(|| reports.try_recv().ok()).collect();
    assert_eq!(told[..2], [Report::Loaded, Report::Moved(1500)]);
    assert!(
        told[2..]
            .iter()
            .all(|report| matches!(report, Report::Position(at) if *at >= 1500)),
        "{told:?}"
    );

    // Started paused at 1 s, it waits there, then plays what's after.
    let playing = std::thread::spawn(move || {
        let mut speakers = Kept::default();
        let ended = play(
            &recording(),
            &mut speakers,
            &controls,
            &normal(),
            &reported,
            Some(1000),
        );
        (ended.unwrap(), speakers.0.len())
    });
    assert_eq!(reports.blocking_recv(), Some(Report::Loaded));
    assert_eq!(reports.blocking_recv(), Some(Report::Position(1000)));
    control.send(Control::Play(true)).unwrap();
    let (ended, samples) = playing.join().unwrap();
    let seconds = samples as f32 / 2.0 / RATE as f32;
    assert!(
        ended && (seconds - (whole - 1.0)).abs() < 0.01,
        "played {seconds} of {whole} s"
    );
}

#[test]
fn keeps_the_recordings_end() {
    // A steady tone 2.3 windows long, which no whole number of windows
    // covers: its last frames still play, at full level, at 1x.
    let frames = WINDOW * 23 / 10;
    let sound: Vec<f32> = [0.5; 2].repeat(frames);
    let mut tempo = Tempo::new();
    let mut output = Vec::new();
    tempo.run(&sound, 1.0, &mut output);
    tempo.finish(1.0, &mut output);
    assert!(
        output.len() >= frames,
        "{} of {frames} frames",
        output.len()
    );
    for frame in &output[HOP..frames] {
        assert!((frame[0] - 0.5).abs() < 1e-3, "{frame:?}");
    }
}

#[test]
fn plays_twice_as_fast_at_the_same_pitch_and_silent_muted() {
    let (_control, controls) = mpsc::channel();
    let (reported, mut reports) = tokio::sync::mpsc::unbounded_channel();
    let mut normal_speed = Kept::default();
    play(
        &recording(),
        &mut normal_speed,
        &controls,
        &normal(),
        &reported,
        None,
    )
    .unwrap();
    while reports.try_recv().is_ok() {}
    let tuning = Tuning::new(VoiceTuning {
        speed: 2.0,
        ..VoiceTuning::default()
    });
    let mut fast = Kept::default();
    assert!(play(&recording(), &mut fast, &controls, &tuning, &reported, None).unwrap());
    // Half the frames, at the same pitch.
    let seconds = fast.0.len() as f32 / 2.0 / RATE as f32;
    assert!((seconds - 1.0).abs() < 0.1, "played {seconds} s");
    let (pitch, was) = (crossings(&fast.0), crossings(&normal_speed.0));
    assert!(
        (pitch / was - 1.0).abs() < 0.1,
        "{pitch} crossings a second, not {was}"
    );
    // The time it tells is the recording's.
    let last = std::iter::from_fn(|| reports.try_recv().ok())
        .filter_map(|report| match report {
            Report::Position(at) => Some(at),
            _ => None,
        })
        .last();
    assert!(last.is_some_and(|at| at >= 1750), "{last:?}");

    tuning.set(VoiceTuning {
        speed: 1.5,
        volume: 0.5,
        muted: true,
    });
    let mut silent = Kept::default();
    assert!(
        play(
            &recording(),
            &mut silent,
            &controls,
            &tuning,
            &reported,
            None
        )
        .unwrap()
    );
    assert!(!silent.0.is_empty());
    assert!(silent.0.iter().all(|sample| *sample == 0));
}
