use super::*;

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
