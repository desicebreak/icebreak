use super::*;
use super::{
    gate::{GATE_HOLD, OPEN_AFTER, WARM_UP},
    speakers::{BEHIND, BLOCK_TIME},
};

#[test]
fn the_raw_microphone_goes_out_as_it_came() {
    // Interleaved stereo, left then right, each 16-bit sample as the
    // same value in full scale: nothing filters, gates or levels it.
    let pair: Vec<i16> = (0..PAIR * BLOCK * 2)
        .map(|at| {
            if at % 2 == 0 {
                (at as i16).wrapping_mul(7)
            } else {
                -1_000
            }
        })
        .collect();
    let mut raw = Raw::default();
    let sent = raw
        .pair(&pair, true, 1.0)
        .expect("voice activity sends")
        .to_vec();
    assert_eq!(sent.len(), pair.len());
    for (sample, value) in pair.iter().zip(&sent) {
        assert_eq!(*value, f32::from(*sample) / 32768.0);
    }
    // Silence stays silence, with no gate holding it back or noise
    // added.
    let silent = vec![0i16; PAIR * BLOCK];
    assert!(
        raw.pair(&silent, true, 1.0)
            .unwrap()
            .iter()
            .all(|value| *value == 0.0)
    );
    assert_eq!(raw.level, -100.0);
    // The key up sends nothing; the volume still applies, clipping at
    // full scale.
    assert!(raw.pair(&pair, false, 1.0).is_none());
    let loud = raw.pair(&[16_384, -32_768], true, 4.0).unwrap();
    assert_eq!(loud, [1.0, -1.0]);
}

#[test]
fn the_boost_raises_and_clips() {
    let mut block = [100i16, -100, 20_000, -20_000, 0];
    boost(&mut block, 1.0);
    assert_eq!(block, [100, -100, 20_000, -20_000, 0], "none leaves it");
    boost(&mut block, 10.0);
    assert_eq!(block, [1_000, -1_000, 32_767, -32_768, 0]);
}

#[test]
fn the_gate_opens_on_speech_with_what_came_just_before() {
    let mut gate = Gate::default();
    let block = |value: f32| [value; BLOCK];
    for _ in 0..WARM_UP {
        assert!(
            gate.block(&block(0.0), -20.0, true).is_empty(),
            "warming up"
        );
    }
    for index in 0..15 {
        assert!(
            gate.block(&block(index as f32), -70.0, true).is_empty(),
            "too quiet to be speech"
        );
        assert!(!gate.is_open());
    }
    // A soft start the suppressor hears as speech opens it after a few
    // blocks, with the 100 ms before.
    let opened = 15 + OPEN_AFTER - 1;
    for index in 15..opened {
        assert!(gate.block(&block(index as f32), -50.0, true).is_empty());
    }
    let firsts: Vec<f32> = gate
        .block(&block(opened as f32), -50.0, true)
        .iter()
        .map(|samples| samples[0])
        .collect();
    assert!(gate.is_open());
    assert_eq!(
        firsts,
        (opened - BEFORE_OPENING as u32..=opened)
            .map(|index| index as f32)
            .collect::<Vec<_>>()
    );
    // Then one block at a time, through a pause shorter than the hold.
    for index in 0..GATE_HOLD - 1 {
        assert_eq!(gate.block(&block(0.0), -70.0, false).len(), 1, "{index}");
    }
    assert!(gate.block(&block(0.0), -70.0, false).is_empty());
    assert!(!gate.is_open());
    // Loud noise opens it whatever the suppressor says; quiet noise doesn't.
    assert!(gate.block(&block(0.0), -55.0, false).is_empty());
    for _ in 1..OPEN_AFTER {
        assert!(gate.block(&block(1.0), -30.0, false).is_empty());
    }
    // With the block that shut it and the quiet noise.
    assert_eq!(
        gate.block(&block(1.0), -30.0, false).len(),
        OPEN_AFTER as usize + 2
    );
}

#[test]
fn a_click_alone_doesnt_open_the_gate() {
    let mut gate = Gate::default();
    let block = [0.0; BLOCK];
    for _ in 0..WARM_UP {
        gate.block(&block, -100.0, false);
    }
    // Blocks taken for speech, or loud ones, one fewer than open it, then
    // quiet.
    for (level, speech) in [(-40.0, true), (-20.0, false)] {
        for _ in 1..OPEN_AFTER {
            assert!(gate.block(&block, level, speech).is_empty());
        }
        assert!(gate.block(&block, -70.0, false).is_empty());
        assert!(!gate.is_open());
    }
}

#[test]
fn the_sensitivity_sets_how_loud_sound_must_be_to_open_the_gate() {
    let mut gate = Gate {
        sensitivity: -30.0,
        ..Gate::default()
    };
    let block = [0.0; BLOCK];
    for _ in 0..WARM_UP {
        gate.block(&block, -100.0, false);
    }
    // Enough blocks of each to open it. Speech must be louder than the
    // sensitivity, and other sounds 18 dB louder still.
    let opens = |gate: &mut Gate, level, speech| {
        for _ in 1..OPEN_AFTER {
            gate.block(&block, level, speech);
        }
        !gate.block(&block, level, speech).is_empty()
    };
    assert!(!opens(&mut gate, -35.0, true));
    assert!(!opens(&mut gate, -15.0, false));
    assert!(opens(&mut gate, -25.0, true));
    let mut gate = Gate {
        sensitivity: -30.0,
        ..Gate::default()
    };
    for _ in 0..WARM_UP {
        gate.block(&block, -100.0, false);
    }
    assert!(opens(&mut gate, -10.0, false));
}

/// Joins the fake Discord's Lounge, unmutes, and beeps where the
/// microphone hears it: the call sends Opus that isn't silence and says
/// it's speaking. Needs `bun testing/fake_discord.ts`,
/// `ICEBREAK_DISCORD_TEST_SERVER`, and a sound server whose default input
/// hears its default output, such as a private PulseAudio of null sinks,
/// or Wine on one.
#[test]
#[ignore = "needs testing/fake_discord.ts, ICEBREAK_DISCORD_TEST_SERVER, ICEBREAK_TEST_AUDIO and sound devices"]
fn a_call_sends_what_the_microphone_hears() {
    // A beep isn't speech, but it's loud enough to open the gate anyway
    // with the suppressor off, which would take a steady tone out.
    icebreak_audio::noise::set(icebreak_audio::noise::Suppressor::Off);
    let call = in_the_lounge(async |server| {
        tokio::task::spawn_blocking(beep).await.unwrap();
        tokio::time::sleep(Duration::from_millis(500)).await;
        newest(&spoken(server))
    });
    assert_eq!(call["undecryptable"], 0);
    assert!(call["voiced"].as_u64().unwrap() > 50, "too little was sent");
    // Once the beeps stop, it says it stopped, as Discord's clients do.
    assert_eq!(call["spoke"], true, "it should say it's speaking");
}

/// As [`a_call_sends_what_the_microphone_hears`], in push-to-talk: beeps
/// with the key up send nothing, and with it held they're sent, and the
/// call says it's speaking until the key comes up. Run it alone, with
/// `--exact`: it turns push-to-talk on for the process.
#[test]
#[ignore = "needs testing/fake_discord.ts, ICEBREAK_DISCORD_TEST_SERVER, ICEBREAK_TEST_AUDIO and sound devices"]
fn push_to_talk_sends_only_while_the_key_is_held() {
    icebreak_audio::noise::set(icebreak_audio::noise::Suppressor::Off);
    icebreak_audio::push_to_talk::set_on(true);
    icebreak_audio::push_to_talk::set_release_delay(
        icebreak_audio::push_to_talk::DEFAULT_RELEASE_DELAY,
    );
    let (up, held) = in_the_lounge(async |server| {
        tokio::task::spawn_blocking(beep).await.unwrap();
        tokio::time::sleep(Duration::from_millis(500)).await;
        let up = newest(&spoken(server));
        icebreak_audio::push_to_talk::hold(true);
        tokio::task::spawn_blocking(beep).await.unwrap();
        icebreak_audio::push_to_talk::hold(false);
        tokio::time::sleep(Duration::from_millis(500)).await;
        (up, newest(&spoken(server)))
    });
    icebreak_audio::push_to_talk::set_on(false);
    eprintln!("with the key up the fake heard {up}, held {held}");
    assert_eq!(
        up["voiced"].as_u64().unwrap_or(0),
        0,
        "sent with the key up"
    );
    assert_ne!(up["spoke"], true, "said it spoke with the key up");
    assert!(held["voiced"].as_u64().unwrap() > 50, "too little was sent");
    assert_eq!(held["spoke"], true, "it should say it's speaking");
    assert_eq!(held["speaking"], 0, "it should say it stopped with the key");
}

/// Joins the fake Discord's Lounge, unmutes, runs `during` with the
/// fake's address, and leaves.
fn in_the_lounge<T>(during: impl AsyncFnOnce(&str) -> T) -> T {
    use icebreak_model::voice::{Command, Phase, State};
    let server =
        icebreak_discord_proto::client::test_server().expect("ICEBREAK_DISCORD_TEST_SERVER");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(tokio::task::LocalSet::new().run_until(async {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        let discord = icebreak_discord_api::service::Discord::start(
            icebreak_discord_api::token::load().unwrap(),
        )
        .unwrap();
        let mut online = discord.snapshots();
        tokio::time::timeout(
            Duration::from_secs(10),
            online.wait_for(|snapshot| {
                snapshot.status == icebreak_discord_api::service::Status::Online
            }),
        )
        .await
        .expect("the fake Discord didn't come online")
        .unwrap();
        let (commands, mut received) = tokio::sync::mpsc::unbounded_channel();
        let (snapshots, mut states) = tokio::sync::watch::channel(State::default());
        let mut state = State::default();
        let call = crate::discord_voice::call(
            &discord,
            "1400000000000000100",
            "1400000000000000103",
            &mut state,
            &mut received,
            &snapshots,
            None,
        );
        let speak = async {
            let connected = tokio::time::timeout(
                Duration::from_secs(20),
                states.wait_for(|state| state.phase == Phase::Connected),
            )
            .await
            .is_ok();
            assert!(
                connected,
                "the call didn't connect: {:?}",
                states.borrow().error
            );
            commands.send(Command::Mute(false)).unwrap();
            let result = during(server).await;
            commands.send(Command::Leave).unwrap();
            result
        };
        tokio::pin!(call);
        // The call ending first is a failure to join.
        let result = tokio::select! {
            ended = &mut call => panic!("the call ended: {ended:?}"),
            result = speak => result,
        };
        call.await.unwrap();
        // Long enough for leaving to reach the fake before the process ends.
        tokio::time::sleep(Duration::from_millis(500)).await;
        result
    }))
}

/// What the fake heard from the newest call, the one with the highest
/// SSRC.
fn newest(sent: &serde_json::Value) -> serde_json::Value {
    eprintln!("the fake heard {sent}");
    sent.as_object()
        .unwrap()
        .iter()
        .max_by_key(|(ssrc, _)| ssrc.parse::<u32>().unwrap())
        .expect("the fake heard no call")
        .1
        .clone()
}

/// Two seconds of beeps on the default speakers.
fn beep() {
    let mut output = icebreak_audio::audio_io::Output::<i16>::open(
        None,
        "Test beeps",
        SAMPLE_RATE,
        1,
        Some(Duration::from_millis(60)),
    )
    .unwrap();
    let mut block = [0i16; BLOCK];
    for index in 0..200 {
        for (at, sample) in block.iter_mut().enumerate() {
            let time = (index * BLOCK + at) as f32 / SAMPLE_RATE as f32;
            let on = index % 40 < 25;
            *sample = if on {
                (8000.0 * (time * 440.0 * std::f32::consts::TAU).sin()) as i16
            } else {
                0
            };
        }
        output.write(&block).unwrap();
    }
    output.drain().unwrap();
}

/// What the fake Discord heard from each call.
fn spoken(server: &str) -> serde_json::Value {
    use std::io::{Read, Write};
    let address = server.trim_start_matches("http://").trim_end_matches('/');
    let mut connection = std::net::TcpStream::connect(address).unwrap();
    write!(
        connection,
        "GET /_control/voice-audio HTTP/1.0\r\nHost: {address}\r\n\r\n"
    )
    .unwrap();
    let mut response = String::new();
    connection.read_to_string(&mut response).unwrap();
    let body = response.split_once("\r\n\r\n").unwrap().1;
    serde_json::from_str(body).unwrap()
}

#[test]
fn hearing_tracks_who_spoke() {
    let (ended, _) = tokio::sync::mpsc::unbounded_channel();
    let hearing = Hearing::new(ended);
    let speech = vec![8_000i16; FRAME * 2];
    let hiss = vec![10i16; FRAME * 2];
    hearing.tick(&[(1, &speech), (2, &hiss)]);
    assert_eq!(hearing.speaking(), vec![1]);
}

const MS: Duration = Duration::from_millis(1);

#[test]
fn a_microphone_that_keeps_up_runs_in_full() {
    let mut pace = Pace::default();
    // Each read waits for the rest of the block; a slow block nearly
    // fills it.
    for took in [3, 4, 9, 3, 9, 9, 2] {
        assert!(!pace.note((10 - took) * MS, took * MS));
    }
    // A device that delivers 30 ms at once: the reads after the first
    // don't wait.
    for _ in 0..20 {
        assert!(!pace.note(27 * MS, 3 * MS));
        assert!(!pace.note(Duration::ZERO, 3 * MS));
        assert!(!pace.note(Duration::ZERO, 3 * MS));
    }
    assert_eq!(pace.times, 0);
}

#[test]
fn a_microphone_held_up_runs_lightly_until_it_catches_up() {
    let mut pace = Pace::default();
    assert!(!pace.note(7 * MS, 3 * MS));
    // A game held the thread up 60 ms: six blocks wait, and are read at
    // once, each in 1 ms lightly.
    assert!(pace.note(5 * MS, 60 * MS));
    let caught_up = (0..10)
        .position(|_| !pace.note(Duration::ZERO, MS))
        .unwrap();
    assert_eq!(caught_up, 5);
    assert!(!pace.note(9 * MS, 3 * MS));
    assert_eq!((pace.times, pace.light), (1, 6));
}

#[test]
fn a_microphone_slower_than_the_audio_runs_lightly_now_and_then() {
    let mut pace = Pace::default();
    // 12 ms of work a block in full, 4 lightly: it falls behind 2 ms a
    // block and catches up 6.
    let mut lightly = false;
    let mut light = 0;
    for _ in 0..1000 {
        lightly = pace.note(Duration::ZERO, if lightly { 4 } else { 12 } * MS);
        light += u32::from(lightly);
    }
    // Behind a few blocks in each 25, never further than BEHIND and a
    // block.
    assert!((100..400).contains(&light), "{light} light blocks");
    assert!(pace.most < BEHIND + BLOCK_TIME);
    assert!(pace.times > 10);
}
