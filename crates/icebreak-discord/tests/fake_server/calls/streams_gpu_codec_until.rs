use super::*;

/// Offers `gpu`, AV1 or H265, first, as a GPU encoder lets Icebreak:
/// Discord chooses it, and when a viewer whose client decodes only H264 and
/// VP8 starts watching, it switches the stream to H264 with op 14, and
/// Icebreak asks for a keyframe to send in it.
pub(super) async fn streams_gpu_codec_until_a_viewer_cant_decode_it(
    discord: &Discord,
    server: &str,
    mine: &icebreak_discord_proto::stream::StreamServer,
    gpu: Codec,
) {
    let sender = StreamSender::start(mine.clone(), 320, 180, 30, vec![gpu, SEND_CODEC]).unwrap();
    let chosen = |codec| {
        let sender = &sender;
        timeout(WAIT, async move {
            while sender.codec() != Some(codec) {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
    };
    chosen(gpu).await.expect("Discord chose the GPU's codec");
    assert!(sender.take_keyframe_request());
    let send = |codec, from: usize| {
        for (index, data) in recording(codec).into_iter().take(3).enumerate() {
            sender.send(Frame {
                data: data.into(),
                codec,
                timestamp: (from + index) as u32 * 3000,
                keyframe: index == 0,
            });
        }
    };
    let received = |frames| async move {
        timeout(WAIT, async {
            loop {
                let body = discord
                    .download(&format!("{server}/_control/video"), 1 << 16)
                    .await
                    .unwrap();
                let streams: serde_json::Value = serde_json::from_slice(&body).unwrap();
                let last = streams["received"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .rfind(|found| found["stream"] == mine.stream_key.as_str())
                    .cloned();
                if let Some(found) = last.filter(|found| found["frames"] == frames) {
                    return found;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("the fake didn't get {frames} frames"))
    };
    send(gpu, 0);
    let video = received(3).await;
    assert_eq!(
        (
            &video["codec"],
            &video["keyframes"],
            &video["width"],
            &video["height"]
        ),
        (
            &serde_json::json!(gpu.name()),
            &serde_json::json!(1),
            &serde_json::json!(320),
            &serde_json::json!(180)
        ),
        "H265's conformance window crops the coded 184 lines"
    );

    post_control(
        server,
        "/_control/stream-viewer?user=bob&decodes=h264,vp8",
        "",
    );
    chosen(Codec::H264).await.expect("Discord switched to H264");
    assert!(sender.take_keyframe_request(), "the new codec starts whole");
    // Frames still in the GPU's codec are dropped rather than sent as H264.
    send(gpu, 3);
    send(Codec::H264, 6);
    let video = received(6).await;
    assert_eq!(
        (
            &video["codec"],
            &video["keyframes"],
            &video["undecryptable"]
        ),
        (
            &serde_json::json!("H264"),
            &serde_json::json!(2),
            &serde_json::json!(0)
        )
    );
    post_control(server, "/_control/stream-viewer?user=bob&stop", "");
    chosen(gpu)
        .await
        .expect("back to the GPU's codec without him");
}

pub(super) async fn wait_for_stream_video(
    discord: &Discord,
    server: &str,
    stream_key: &str,
    mut ready: impl FnMut(&serde_json::Value) -> bool,
) -> serde_json::Value {
    timeout(WAIT, async {
        loop {
            let body = discord
                .download(&format!("{server}/_control/video"), 1 << 16)
                .await
                .unwrap();
            let streams: serde_json::Value = serde_json::from_slice(&body).unwrap();
            let last = streams["received"]
                .as_array()
                .unwrap()
                .iter()
                .rfind(|found| found["stream"] == stream_key)
                .cloned();
            if let Some(found) = last
                && ready(&found)
            {
                return found;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("the fake didn't receive the expected frames for {stream_key}"))
}

/// How long a voice server's silence takes to notice and recover from: a
/// heartbeat goes unanswered until the next is due, 5 seconds later, and the
/// one before it may have just gone.
pub(super) const SILENCE: Duration = Duration::from_secs(25);

/// The stream's server drops its connection without a word, as one
/// restarting or draining does: the stream resumes, keeping its SSRC and what
/// it sent; and when the server refuses the resume, it identifies again; and
/// when the server goes silent, it resumes too, all while it stays connected
/// for Icebreak.
pub(super) async fn a_stream_comes_back_when_its_server_drops_it(
    discord: &Discord,
    server: &str,
    mine: &icebreak_discord_proto::stream::StreamServer,
) {
    let sender = StreamSender::start(mine.clone(), 320, 180, 30, vec![SEND_CODEC]).unwrap();
    let recovered = |resumes: u64, identifies: u64, wait: Duration| {
        let sender = &sender;
        timeout(wait, async move {
            loop {
                let counts: serde_json::Value =
                    serde_json::from_str(&control(server, "GET", "/_control/stream-drop", ""))
                        .unwrap();
                if counts == serde_json::json!({"resumes": resumes, "identifies": identifies})
                    && sender.take_keyframe_request()
                {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
    };
    timeout(WAIT, async {
        while sender.link() != Link::Connected {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the stream didn't connect");
    assert!(sender.take_keyframe_request());
    send_recording(&sender, SEND_CODEC, 0, 3).await;
    let first = wait_for_stream_video(discord, server, &mine.stream_key, |found| {
        found["frames"] == 3
    })
    .await;

    control(server, "POST", "/_control/stream-drop", "");
    recovered(1, 0, WAIT)
        .await
        .expect("the stream didn't resume, asking for a keyframe");
    assert_eq!(sender.link(), Link::Connected);
    send_recording(&sender, SEND_CODEC, 3, 3).await;
    let resumed = wait_for_stream_video(discord, server, &mine.stream_key, |found| {
        found["frames"] == 6
    })
    .await;
    assert_eq!(resumed["ssrc"], first["ssrc"], "a resume keeps the session");
    assert_eq!(resumed["undecryptable"], 0);

    control(server, "POST", "/_control/stream-drop?refuse", "");
    recovered(1, 1, WAIT)
        .await
        .expect("the stream didn't connect again, asking for a keyframe");
    assert_eq!(sender.link(), Link::Connected);
    send_recording(&sender, SEND_CODEC, 6, 3).await;
    let again = wait_for_stream_video(discord, server, &mine.stream_key, |found| {
        found["frames"] == 3
    })
    .await;
    assert_ne!(again["ssrc"], first["ssrc"], "a new connection");
    assert_eq!(again["undecryptable"], 0);
    assert_eq!(
        again["speaking"], 2,
        "the new connection marks its sound again"
    );

    control(server, "POST", "/_control/stream-drop?silent", "");
    recovered(1, 0, SILENCE)
        .await
        .expect("the stream didn't notice the server went silent");
    assert_eq!(sender.link(), Link::Connected);
    send_recording(&sender, SEND_CODEC, 9, 3).await;
    let unsilenced = wait_for_stream_video(discord, server, &mine.stream_key, |found| {
        found["frames"] == 6
    })
    .await;
    assert_eq!(
        unsilenced["ssrc"], again["ssrc"],
        "a resume keeps the session"
    );
}

/// Reads frames of a watched stream until `count` came, or fails.
pub(super) fn frames_until(receiver: &StreamReceiver, count: usize) {
    let deadline = std::time::Instant::now() + WAIT;
    let mut frames = 0;
    while frames < count {
        assert!(
            std::time::Instant::now() < deadline,
            "only {frames} frames arrived: {:?}",
            receiver.link()
        );
        frames += usize::from(receiver.next(Duration::from_millis(100)).is_some());
    }
}

/// Waits until the fake counted these stream resumes and identifies since
/// its last drop, while `receiver` stays connected, then empties the frames
/// that came before.
pub(super) async fn watch_recovered(
    server: &str,
    receiver: &StreamReceiver,
    resumes: u64,
    identifies: u64,
    wait: Duration,
) {
    let expected = serde_json::json!({"resumes": resumes, "identifies": identifies});
    timeout(wait, async {
        while serde_json::from_str::<serde_json::Value>(&control(
            server,
            "GET",
            "/_control/stream-drop",
            "",
        ))
        .unwrap()
            != expected
        {
            assert_eq!(receiver.link(), Link::Connected);
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("the watched stream didn't recover: {expected}"));
    assert_eq!(receiver.link(), Link::Connected);
    while receiver.next(Duration::ZERO).is_some() {}
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn watching_comes_back_when_the_stream_server_drops_it() {
    let Fixture {
        _fake,
        discord,
        server,
        guild,
        lounge,
        bob,
        ..
    } = Fixture::start("watching_comes_back_when_the_stream_server_drops_it").await;
    let assigned = discord.join(&guild, &lounge).await.unwrap();
    let _call = timeout(
        WAIT,
        Call::connect(&assigned, &guild, &lounge, Arc::new(Quiet)),
    )
    .await
    .expect("timed out connecting to voice")
    .unwrap();
    let watched = discord
        .watch(&stream::key(&guild, &lounge, &bob))
        .await
        .unwrap();
    let receiver = StreamReceiver::start(watched, vec![Codec::H264, Codec::Vp8]).unwrap();
    frames_until(&receiver, 5);

    // Dropped without a word, it resumes, and the picture goes on.
    post_control(server, "/_control/stream-drop?viewer", "");
    watch_recovered(server, &receiver, 1, 0, WAIT).await;
    frames_until(&receiver, 5);
    // A resume refused, it connects again, and the picture starts over.
    post_control(server, "/_control/stream-drop?viewer&refuse", "");
    watch_recovered(server, &receiver, 1, 1, WAIT).await;
    frames_until(&receiver, 5);
    // A server gone silent is noticed, and resumed.
    post_control(server, "/_control/stream-drop?viewer&silent", "");
    watch_recovered(server, &receiver, 1, 0, SILENCE).await;
    frames_until(&receiver, 5);
}

/// A voice server that stops answering, heartbeats included, is noticed
/// by the next heartbeat, and the call resumes, as Discord's client does.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn a_call_resumes_when_the_voice_server_goes_silent() {
    let Fixture {
        _fake,
        discord,
        server,
        guild,
        lounge,
        ..
    } = Fixture::start("a_call_resumes_when_the_voice_server_goes_silent").await;
    let assigned = discord.join(&guild, &lounge).await.unwrap();
    let mut call = timeout(
        WAIT,
        Call::connect(&assigned, &guild, &lounge, Arc::new(Quiet)),
    )
    .await
    .expect("timed out connecting to voice")
    .unwrap();
    let (microphone, input) = icebreak_discord_voice_net::voice::live_microphone();
    let track = call.play(input);

    post_control(server, "/_control/voice-drop?silent", "");
    timeout(SILENCE, async {
        while control(server, "GET", "/_control/voice-drop", "") != r#"{"resumes":1,"limited":0}"# {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("the call didn't notice the voice server went silent");
    let before = call_audio(server, &assigned.token)["packets"]
        .as_u64()
        .unwrap_or(0);
    say(&microphone, 15).await;
    until("audio went out after resuming", || {
        call_audio(server, &assigned.token)["packets"]
            .as_u64()
            .unwrap_or(0)
            >= before + 10
    })
    .await;
    assert_eq!(
        call_audio(server, &assigned.token)["resumed"],
        1,
        "the same session"
    );
    track.pause().unwrap();
    call.leave();
}

pub(super) async fn send_recording(sender: &StreamSender, codec: Codec, from: usize, count: usize) {
    let frames = recording(codec);
    assert!(
        frames.len() >= count,
        "not enough {codec:?} recording frames"
    );
    for (index, data) in frames.into_iter().take(count).enumerate() {
        sender.send(Frame {
            data: data.into(),
            codec,
            timestamp: (from + index) as u32 * 3000,
            keyframe: index == 0,
        });
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
}
