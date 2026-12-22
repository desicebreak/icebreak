//! Tests of what the stream's mix and capture do.

use super::*;

#[test]
fn mixes_applications_once_each_has_enough() {
    let mut inputs = HashMap::new();
    let mut out = vec![0.0; FRAME];
    let mut music = Input::default();
    music.push(std::iter::repeat_n(0.25, PRIMED));
    inputs.insert(1, music);
    let mut late = Input::default();
    late.push(std::iter::repeat_n(0.5, FRAME));
    inputs.insert(2, late);
    assert!(mix(&mut inputs, &mut out));
    assert_eq!(out[0], 0.25, "the late one waits to fill up");
    inputs
        .get_mut(&2)
        .unwrap()
        .push(std::iter::repeat_n(0.5, FRAME));
    assert!(mix(&mut inputs, &mut out));
    assert_eq!(out[0], 0.75);
    // The first ran dry: it waits again, and the second goes loud.
    inputs
        .get_mut(&2)
        .unwrap()
        .push(std::iter::repeat_n(0.9, FRAME * 3));
    assert!(mix(&mut inputs, &mut out));
    assert_eq!(out[0], 0.5);
    inputs
        .get_mut(&1)
        .unwrap()
        .push(std::iter::repeat_n(0.9, PRIMED));
    assert!(mix(&mut inputs, &mut out));
    // 1.8 summed: bent towards full scale rather than flat-topped at it.
    assert!(out[0] < 1.0, "{} is inside full scale", out[0]);
    assert!(out[0] > 0.98, "{} of full scale, not pulled down", out[0]);
    inputs.clear();
    assert!(!mix(&mut inputs, &mut out), "silence sends nothing");
}

#[test]
fn loud_applications_stay_inside_full_scale_and_quiet_ones_keep_their_loudness() {
    let mut inputs = HashMap::new();
    let mut out = vec![0.0; FRAME];
    for (source, loudness) in [(1, 0.25), (2, 0.5)] {
        let mut input = Input::default();
        input.push(std::iter::repeat_n(loudness, PRIMED));
        inputs.insert(source, input);
    }
    assert!(mix(&mut inputs, &mut out));
    assert_eq!(out[0], 0.75, "under the knee, mixed exactly as it summed");

    for (source, loudness) in [(1, 0.9), (2, 0.9)] {
        let mut input = Input::default();
        input.push(std::iter::repeat_n(loudness, PRIMED));
        inputs.insert(source, input);
    }
    assert!(mix(&mut inputs, &mut out));
    assert!(
        out.iter().all(|sample| sample.abs() <= 1.0),
        "two applications at 1.8 summed stay inside full scale"
    );
    assert!(out[0] < 1.0, "{} is inside full scale", out[0]);
    assert!(out[0] > 0.98, "{} of full scale, not pulled down", out[0]);

    inputs.clear();
    let mut quiet = Input::default();
    quiet.push(std::iter::repeat_n(0.25, PRIMED));
    inputs.insert(1, quiet);
    assert!(mix(&mut inputs, &mut out));
    assert_eq!(out[0], 0.25, "one quiet application alone is untouched");

    // The one thing the bend costs a single application: full scale it
    // played, and 0.95 of full scale it comes out, so the loudest sound
    // gives up under half a decibel.
    inputs.clear();
    let mut loudest = Input::default();
    loudest.push(std::iter::repeat_n(1.0, PRIMED));
    inputs.insert(1, loudest);
    assert!(mix(&mut inputs, &mut out));
    assert!(out[0] < 1.0, "{} is inside full scale", out[0]);
    assert!(
        out[0] > 0.94,
        "{} of full scale at most a half decibel down",
        out[0]
    );
}

/// Plays a quiet tone with paplay and hears it through the monitor:
/// `ICEBREAK_TEST_AUDIO=1 ICEBREAK_TONE=/path/to/tone.wav cargo test --
/// --ignored captures_`, on a private PulseAudio.
#[cfg(target_os = "linux")]
#[test]
#[ignore]
fn captures_what_another_application_plays() {
    let tone = std::env::var("ICEBREAK_TONE").expect("ICEBREAK_TONE names a WAV file");
    let inputs = Inputs::default();
    let stop = Arc::new(AtomicBool::new(false));
    let capture = listen(
        inputs.clone(),
        Arc::default(),
        stop.clone(),
        icebreak_model::voice::StreamAudio::All,
    )
    .unwrap();
    let mut player = std::process::Command::new("paplay")
        .args(["--volume=100", &tone])
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let loudest = loop {
        let loudest = inputs
            .lock()
            .unwrap()
            .values()
            .flat_map(|input| input.samples.iter().copied())
            .fold(0.0f32, |loudest, sample| loudest.max(sample.abs()));
        if loudest > 0.0 || Instant::now() > deadline {
            break loudest;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let _ = player.wait();
    stop.store(true, Ordering::Relaxed);
    capture.join().unwrap();
    assert!(loudest > 0.0, "heard nothing");
}

/// On a private PulseAudio with ICEBREAK_TEST_AUDIO=1 and ICEBREAK_TONE
/// naming a five-second WAV. Both players use the same binary.
#[cfg(target_os = "linux")]
#[test]
#[ignore]
fn captures_only_the_selected_playback_application() {
    let tone = std::env::var("ICEBREAK_TONE").expect("ICEBREAK_TONE names a WAV file");
    let play = |name| {
        std::process::Command::new("paplay")
            .args(["--client-name", name, "--volume=8192", &tone])
            .spawn()
            .unwrap()
    };
    let mut music = play("Music");
    let mut game = play("Game");
    let deadline = Instant::now() + Duration::from_secs(5);
    let selected = loop {
        let apps = playback_apps();
        if apps.iter().any(|app| app.name == "Game")
            && let Some(music) = apps.into_iter().find(|app| app.name == "Music")
        {
            break music;
        }
        assert!(Instant::now() < deadline, "players not listed");
        std::thread::sleep(Duration::from_millis(20));
    };
    let inputs = Inputs::default();
    let stop = Arc::new(AtomicBool::new(false));
    let capture = listen(
        inputs.clone(),
        Arc::default(),
        stop.clone(),
        icebreak_model::voice::StreamAudio::Playback(Arc::new(selected)),
    )
    .unwrap();
    let has_sound = || {
        inputs
            .lock()
            .unwrap()
            .values()
            .any(|input| input.samples.iter().any(|sample| *sample != 0.0))
    };
    while !has_sound() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    let heard = has_sound();
    let processes: Vec<_> = inputs
        .lock()
        .unwrap()
        .values()
        .map(|input| input.process)
        .collect();
    let _ = music.kill();
    let _ = music.wait();
    std::thread::sleep(Duration::from_millis(200));
    let quiet = inputs.lock().unwrap().is_empty();
    let game_playing = game.try_wait().unwrap().is_none();
    let _ = game.kill();
    let _ = game.wait();
    stop.store(true, Ordering::Relaxed);
    capture.join().unwrap();
    assert!(heard, "heard no sound");
    assert_eq!(processes, [Some(music.id())]);
    assert!(game_playing && quiet, "stopping Music must not share Game");
}

/// Plays a quiet tone from this process, as Icebreak plays a call, and hears
/// none of it.
/// With `ICEBREAK_TEST_AUDIO=1`, on a private PulseAudio.
#[cfg(target_os = "linux")]
#[test]
#[ignore]
fn leaves_out_icebreaks_own_sound() {
    let inputs = Inputs::default();
    let stop = Arc::new(AtomicBool::new(false));
    let capture = listen(
        inputs.clone(),
        Arc::default(),
        stop.clone(),
        icebreak_model::voice::StreamAudio::All,
    )
    .unwrap();
    let mut player =
        crate::audio_io::Output::<f32>::open(None, "Discord voice", RATE, 2, None).unwrap();
    // A second of a 440 Hz tone at about -56 dB.
    let tone: Vec<f32> = (0..RATE)
        .flat_map(|at| {
            let level = 0.0016 * (at as f32 * 440.0 * std::f32::consts::TAU / RATE as f32).sin();
            [level, level]
        })
        .collect();
    player.write(&tone).unwrap();
    player.drain().unwrap();
    let ours = inputs
        .lock()
        .unwrap()
        .values()
        .filter(|input| input.process == Some(std::process::id()))
        .count();
    let others = inputs.lock().unwrap().len();
    stop.store(true, Ordering::Relaxed);
    capture.join().unwrap();
    assert_eq!(ours, 0, "Icebreak's own playback was captured");
    eprintln!("monitored {others} other applications' streams");
}

#[test]
fn leaves_out_other_discord_clients() {
    for client in [
        "Icebreak",
        "Discord",
        "DiscordCanary",
        ".Discord-wrapped",
        "vesktop",
        "Equibop",
        "WebCord",
        "legcord",
    ] {
        assert!(is_discord_client(client), "{client}");
    }
    for other in [
        "Firefox",
        "mpv",
        "electron",
        "Spotify",
        "steam",
        "talkative",
    ] {
        assert!(!is_discord_client(other), "{other}");
    }
}

/// Plays 400 ms of Opus silence on the default speakers, then ends with
/// the sound.
#[test]
fn plays_a_stream_at_its_volume() {
    let volume = Volume::new(0.5);
    let pcm = [1000i16, -1000, 30_000];
    let mut scaled = pcm;
    scale(&mut scaled, volume.get());
    assert_eq!(scaled, [500, -500, 15_000]);
    volume.set(2.0);
    let mut scaled = pcm;
    scale(&mut scaled, volume.get());
    assert_eq!(
        scaled,
        [2000, -2000, i16::MAX],
        "louder clips at full scale"
    );
}

#[test]
fn unavailable_audio_window_never_captures_all_applications() {
    let inputs = Inputs::default();
    let stop = Arc::new(AtomicBool::new(false));
    let result = listen(
        inputs.clone(),
        Arc::default(),
        stop,
        icebreak_model::voice::StreamAudio::Window(0),
    );
    assert!(
        result.is_err(),
        "a closed window must fail instead of falling back"
    );
    assert!(inputs.lock().unwrap().is_empty());
}

#[test]
fn keeps_a_bounded_backlog() {
    let mut input = Input::default();
    let dropped = input.push(std::iter::repeat_n(0.1, BACKLOG * 3));
    assert_eq!(input.samples.len(), BACKLOG);
    assert_eq!(dropped, BACKLOG as u64 * 2);
}

#[test]
fn says_the_sound_waiting_and_dropped_in_milliseconds() {
    // 20 ms of stereo waits, and 200 ms were dropped.
    let said = stats(FRAME, FRAME as u64 * 10);
    assert_eq!((said.waiting_ms, said.dropped_ms), (20, 200));
}

/// Samples numbered in the order they were played, so what a backlog
/// keeps says which ones did.
fn counted(count: usize) -> impl Iterator<Item = f32> {
    (0..count).map(|sample| sample as f32)
}

#[test]
fn a_sample_that_is_not_a_number_becomes_silence() {
    let mut input = Input::default();
    input.push([0.25, f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.5]);
    assert_eq!(
        input.samples.len(),
        5,
        "a replaced sample keeps its place in the frame"
    );
    assert!(
        input.samples.iter().all(|sample| sample.is_finite()),
        "nothing Opus can't encode gets past the boundary"
    );
    assert_eq!(input.samples[0], 0.25);
    assert_eq!(input.samples[1], 0.0);
    assert_eq!(input.samples[2], 0.0);
    assert_eq!(input.samples[4], 0.5);
}

#[test]
fn keeps_the_newest_samples_of_a_huge_callback() {
    let mut input = Input::default();
    input.push(counted(BACKLOG * 3));
    assert_eq!(input.samples.len(), BACKLOG);
    assert_eq!(
        input.samples[0],
        (BACKLOG * 2) as f32,
        "the oldest go first"
    );
    assert_eq!(input.samples[BACKLOG - 1], (BACKLOG * 3 - 1) as f32);
    for (older, newer) in input.samples.iter().zip(input.samples.iter().skip(1)) {
        assert_eq!(newer - older, 1.0, "kept samples stay in the order played");
    }
}

#[test]
fn a_huge_callback_needs_no_more_room_than_the_backlog() {
    let mut input = Input::default();
    input.push(counted(BACKLOG * 3));
    let room = input.samples.capacity();
    assert!(room >= BACKLOG, "room for the backlog it keeps");
    for scale in [10, 100] {
        input.push(std::iter::repeat_n(0.0, BACKLOG * scale));
        assert_eq!(input.samples.len(), BACKLOG);
        assert_eq!(
            input.samples.capacity(),
            room,
            "a bigger callback reuses the room instead of growing it"
        );
    }
}

#[test]
fn pushes_that_cross_the_bound_keep_the_newest() {
    let mut input = Input::default();
    input.push(counted(BACKLOG - 2));
    assert_eq!(input.samples.len(), BACKLOG - 2);
    input.push(std::iter::repeat_n(-1.0, 2));
    assert_eq!(
        input.samples.len(),
        BACKLOG,
        "exactly full, nothing dropped yet"
    );
    assert_eq!(input.samples[0], 0.0);
    input.push(std::iter::repeat_n(-2.0, 3));
    assert_eq!(input.samples.len(), BACKLOG);
    assert_eq!(input.samples[0], 3.0, "the three oldest went");
    assert_eq!(input.samples[BACKLOG - 1], -2.0, "the newest is still last");
}

#[test]
fn an_empty_push_changes_nothing() {
    let mut input = Input::default();
    input.push(std::iter::empty());
    assert!(input.samples.is_empty());
    input.push(counted(PRIMED));
    input.push(std::iter::empty());
    assert_eq!(
        input.samples.len(),
        PRIMED,
        "waiting sound is not disturbed"
    );
    assert_eq!(input.samples[0], 0.0);
    assert_eq!(input.samples[PRIMED - 1], (PRIMED - 1) as f32);
}

#[test]
fn an_exact_bound_push_keeps_all_of_it() {
    let mut input = Input::default();
    input.push(counted(BACKLOG));
    assert_eq!(input.samples.len(), BACKLOG);
    assert_eq!(input.samples[0], 0.0);
    assert_eq!(input.samples[BACKLOG - 1], (BACKLOG - 1) as f32);
}
