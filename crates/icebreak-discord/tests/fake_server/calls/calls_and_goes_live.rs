use super::*;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn calls_and_goes_live() {
    let Fixture {
        _fake,
        discord,
        server,
        guild,
        lounge,
        bob,
        ..
    } = Fixture::start("calls_and_goes_live").await;
    let mut live = discord.live();
    // Go Live: watching Bob needs the voice channel; then Alice joins the
    // call, watches him and shares her own screen.
    let bob_stream = stream::key(&guild, &lounge, &bob);
    let refused = discord.watch(&bob_stream).await.unwrap_err();
    assert_eq!(refused.to_string(), "Join the call to watch its streams.");
    let assigned = discord.join(&guild, &lounge).await.unwrap();
    let hearer = std::sync::Arc::new(Hearer::default());
    let mut call = timeout(
        WAIT,
        Call::connect(&assigned, &guild, &lounge, hearer.clone()),
    )
    .await
    .expect("timed out connecting to voice")
    .unwrap();
    let in_lounge = |snapshot: &Snapshot| {
        snapshot.voice.get(&lounge).and_then(|members| {
            members
                .iter()
                .find(|member| member.name == "Alice")
                .map(|member| member.streaming)
        })
    };
    snapshot_where(&discord, |snapshot| in_lounge(snapshot).is_some()).await;

    // Discord moves the call to another voice server, which Icebreak hears of
    // and connects to, while the call goes on.
    post_control(server, "/_control/voice-move", "");
    let moved = live_where(&mut live, |event| match event {
        Live::VoiceMoved {
            guild: moved,
            server,
        } if moved == guild => Some(server),
        _ => None,
    })
    .await;
    assert_eq!(moved.token, "fake-voice-token-moved");
    assert_eq!(moved.session_id, assigned.session_id);
    timeout(WAIT, call.move_to(&moved, &lounge))
        .await
        .expect("timed out moving the call")
        .unwrap();
    let identified: Vec<String> = serde_json::from_str(&crate::control(
        server,
        "GET",
        "/_control/voice-identifies",
        "",
    ))
    .unwrap();
    assert_eq!(
        identified.last().map(String::as_str),
        Some("fake-voice-token-moved")
    );

    // The call's audio, on the server it moved to: Alice's microphone goes
    // out as Opus, marked speaking, then five silent frames when it stops.
    let (microphone, input) = icebreak_discord_voice_net::voice::live_microphone();
    let track = call.play(input);
    say(&microphone, 15).await;
    track.pause().unwrap();
    until("Alice's microphone stopped", || {
        call_audio(server, "fake-voice-token-moved")["speaking"] == serde_json::json!([1, 0])
    })
    .await;
    let sent = call_audio(server, "fake-voice-token-moved");
    assert!(sent["packets"].as_u64().unwrap() >= 15, "{sent}");
    assert_eq!(sent["undecryptable"], 0, "{sent}");
    assert_eq!(sent["silent"], 5, "{sent}");
    // Bob speaks: his tone comes through, decoded.
    let bob_user: u64 = bob.parse().unwrap();
    post_control(server, "/_control/bob-speak", "");
    until("Bob's tone was heard", || {
        hearer
            .0
            .lock()
            .unwrap()
            .get(&bob_user)
            .copied()
            .unwrap_or(0)
            > 3_000
    })
    .await;
    // The voice server restarts: the call resumes and carries on.
    post_control(server, "/_control/voice-drop", "");
    until("the call resumed", || {
        call_audio(server, "fake-voice-token-moved")["resumed"] == 1
    })
    .await;
    let before = call_audio(server, "fake-voice-token-moved")["packets"]
        .as_u64()
        .unwrap();
    track.play().unwrap();
    say(&microphone, 10).await;
    track.pause().unwrap();
    until("audio went out after resuming", || {
        call_audio(server, "fake-voice-token-moved")["packets"]
            .as_u64()
            .unwrap()
            >= before + 10
    })
    .await;
    // The call measures its connection, as Discord's voice panel shows it:
    // the heartbeats' round trips, and the share of this account's audio
    // Discord's receiver reports say was lost.
    // The fake reports every 50 packets, and the share is read from two
    // reports in a row while it's lost; `say` pushes a frame a little less
    // often than the call ticks, and a tick without a whole frame sends
    // nothing, so this leaves a margin.
    post_control(server, "/_control/voice-link?loss=10", "");
    track.play().unwrap();
    say(&microphone, 160).await;
    track.pause().unwrap();
    post_control(server, "/_control/voice-link", "");
    let stats = call.stats();
    until("a ping and the loss were measured", || {
        let read = stats.read();
        !read.pings.is_empty() && read.loss.is_some_and(|loss| (9.0..=11.0).contains(&loss))
    })
    .await;
    assert!(!stats.read().end_to_end, "the fake has no DAVE");
    cameras_in_call(
        server,
        &discord,
        &mut call,
        (&guild, &lounge, "fake-voice-token-moved"),
        bob_user,
    )
    .await;

    let watched = discord.watch(&bob_stream).await.unwrap();
    assert_eq!(watched.stream_key, bob_stream);
    assert_eq!(watched.rtc_server_id, "fake-rtc");
    assert!(!watched.session_id.is_empty() && !watched.endpoint.is_empty());

    // Bob's video arrives whole: the recording's frames, in order, from the
    // first keyframe, in VP8, in H264, and in H265, AV1 or VP9 to a viewer
    // that decodes it, while one that doesn't gets H264, though the fake loses
    // one packet on the way and delivers another late each time.
    let older = vec![Codec::H264, Codec::Vp8];
    let all = vec![Codec::Av1, Codec::H265, Codec::H264, Codec::Vp9, Codec::Vp8];
    for (codec, name, decodes) in [
        (Codec::Vp8, "vp8", older.clone()),
        (Codec::H264, "h264", older.clone()),
        (Codec::H265, "h265", all.clone()),
        (Codec::H264, "h265", older.clone()),
        (Codec::Av1, "av1", all.clone()),
        (Codec::H264, "av1", older.clone()),
        (Codec::Vp9, "vp9", all),
        (Codec::H264, "vp9", older),
    ] {
        stream_codec(server, name);
        let watched = watched.clone();
        let frames = tokio::task::spawn_blocking(move || watch_frames(&watched, decodes, 12))
            .await
            .unwrap();
        let expected = recording(codec);
        assert!(frames[0].2, "{codec:?} starts with a keyframe");
        for (index, (received, data, _)) in frames.iter().enumerate() {
            assert_eq!(*received, codec);
            assert!(data == &expected[index], "{codec:?} frame {index} differs");
        }
    }
    let body = discord
        .download(&format!("{server}/_control/video"), 1 << 16)
        .await
        .unwrap();
    let repairs = serde_json::from_slice::<serde_json::Value>(&body).unwrap()["repairs"].clone();
    assert_eq!(
        (repairs["dropped"].as_u64(), repairs["reordered"].as_u64()),
        (Some(8), Some(8))
    );
    assert!(
        repairs["nacks"].as_u64() >= Some(2) && repairs["resent"].as_u64() >= Some(2),
        "the lost packets were asked for and resent: {repairs}"
    );
    assert!(repairs["receiverReports"].as_u64() >= Some(1), "{repairs}");
    stream_codec(server, "vp8");
    discord.end_stream(&bob_stream);
    let reason = live_where(&mut live, |event| match event {
        Live::StreamEnded { stream_key, reason } if stream_key == bob_stream => Some(reason),
        _ => None,
    })
    .await;
    assert_eq!(reason.as_deref(), Some("user_requested"));

    let mine = discord.go_live(&guild, &lounge).await.unwrap();
    assert_eq!(
        stream::parse(&mine.stream_key),
        Some((guild.as_str(), lounge.as_str(), mine.user_id.as_str()))
    );
    assert_eq!(
        mine.session_id, watched.session_id,
        "both reuse the voice session"
    );
    snapshot_where(&discord, |snapshot| in_lounge(snapshot) == Some(true)).await;
    // The fake starts streams paused, and Icebreak unpauses its own at once.
    live_where(&mut live, |event| match event {
        Live::StreamUpdated {
            stream_key,
            paused: false,
            ..
        } if stream_key == mine.stream_key => Some(()),
        _ => None,
    })
    .await;
    // Someone starting and stopping watching shows in the stream's viewers.
    post_control(server, "/_control/stream-viewer?user=bob", "");
    live_where(&mut live, |event| match event {
        Live::StreamUpdated {
            stream_key,
            viewers,
            ..
        } if stream_key == mine.stream_key && viewers == ["1400000000000000002"] => Some(()),
        _ => None,
    })
    .await;
    post_control(server, "/_control/stream-viewer?user=bob&stop", "");
    live_where(&mut live, |event| match event {
        Live::StreamUpdated {
            stream_key,
            viewers,
            ..
        } if stream_key == mine.stream_key && viewers.is_empty() => Some(()),
        _ => None,
    })
    .await;
    // Discord moves the stream to another server, which Icebreak hears of.
    post_control(server, "/_control/stream-move", &mine.stream_key);
    let moved = live_where(&mut live, |event| match event {
        Live::StreamMoved(moved) if moved.stream_key == mine.stream_key => Some(moved),
        _ => None,
    })
    .await;
    assert_eq!(moved.rtc_server_id, "fake-rtc-moved");
    assert_eq!(
        (&moved.session_id, &moved.token),
        (&mine.session_id, &mine.token)
    );

    // The stream's video: the recording's first frames in the codec Icebreak
    // sends, a 320x180 keyframe and then deltas, arrive decrypted and whole
    // at the fake.
    let sender =
        StreamSender::start(mine.clone(), 320, 180, 30, vec![SEND_CODEC], BALANCED).unwrap();
    timeout(WAIT, async {
        while sender.link() == Link::Connecting {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(sender.link(), Link::Connected);
    assert!(
        sender.take_keyframe_request(),
        "the stream starts with a keyframe"
    );
    let sound = sender.sound();
    for (index, data) in recording(SEND_CODEC).into_iter().take(5).enumerate() {
        sender.send_at(
            Frame {
                data: data.into(),
                codec: SEND_CODEC,
                timestamp: index as u32 * 3000,
                keyframe: index == 0,
            },
            320,
            180,
            if index < 3 { 30 } else { 15 },
        );
        // Opus's 20 ms of silence.
        sound.send(Sound {
            opus: vec![0xf8, 0xff, 0xfe],
            timestamp: index as u32 * 960,
        });
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    let video = timeout(WAIT, async {
        loop {
            let body = discord
                .download(&format!("{server}/_control/video"), 1 << 16)
                .await
                .unwrap();
            let streams: serde_json::Value = serde_json::from_slice(&body).unwrap();
            if let Some(found) = streams["received"]
                .as_array()
                .unwrap()
                .iter()
                .find(|found| {
                    found["stream"] == mine.stream_key.as_str()
                        && found["frames"] == 5
                        && found["audioPackets"] == 5
                        && found["retransmitted"] == 1
                })
            {
                return found.clone();
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("the fake didn't get five frames");
    assert_eq!(video["undecryptable"], 0);
    assert_eq!(video["unattached"], 0, "every packet names its stream");
    assert_eq!(video["audioUndecryptable"], 0);
    assert_eq!(
        video["badRetransmissions"], 0,
        "the reported packet came back as RTX"
    );
    assert_eq!(
        video["audioSenderReports"], 1,
        "one report in the first second"
    );
    assert_eq!(video["speaking"], 2, "the sound is marked as soundshare");
    assert_eq!(
        video["maxFramerate"], 15,
        "the updated frame rate reached the same stream"
    );
    // The stream's preview: a JPEG's start and end, as a data URI.
    discord
        .stream_preview(&mine.stream_key, "data:image/jpeg;base64,/9j/2Q==")
        .await
        .unwrap();
    assert!(
        discord
            .stream_preview(&bob_stream, "data:image/jpeg;base64,/9j/2Q==")
            .await
            .is_err(),
        "only the streamer shows a preview"
    );
    let body = discord
        .download(&format!("{server}/_control/video"), 1 << 16)
        .await
        .unwrap();
    let previews: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        previews["previews"],
        serde_json::json!([{"stream": mine.stream_key, "bytes": 4, "jpeg": true}])
    );
    assert_eq!(video["senderReports"], 1, "one report in the first second");
    assert!(video["reportedPackets"].as_u64() >= Some(1));
    assert_eq!(
        (
            video["keyframes"].as_u64(),
            video["width"].as_u64(),
            video["height"].as_u64()
        ),
        (Some(1), Some(320), Some(180))
    );
    assert_eq!(
        video["announced"],
        serde_json::json!({"type": "fixed", "width": 320, "height": 180})
    );
    // The fake decodes the first keyframe, as a viewer would show it.
    let decoded = timeout(WAIT, async {
        loop {
            let body = discord
                .download(&format!("{server}/_control/video"), 1 << 16)
                .await
                .unwrap();
            let streams: serde_json::Value = serde_json::from_slice(&body).unwrap();
            let found = streams["received"]
                .as_array()
                .unwrap()
                .iter()
                .find(|found| found["stream"] == mine.stream_key.as_str())
                .cloned()
                .unwrap();
            if found.get("decoded").is_some() || found.get("decodeError").is_some() {
                return found;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("the fake decoded no keyframe");
    assert_eq!(decoded.get("decodeError"), None, "{decoded}");
    assert_eq!(
        (
            decoded["decoded"]["width"].as_u64(),
            decoded["decoded"]["height"].as_u64()
        ),
        (Some(320), Some(180))
    );
    // What the call's details show: the video's bytes and packets, and the
    // one packet the fake reported lost, resent.
    let sent = sender.sent();
    assert!(sent.video_bytes > 1000, "{sent:?}");
    assert!(sent.video_packets > 1, "{sent:?}");
    assert_eq!(sent.resent, 1);
    drop(sender);
    a_stream_comes_back_when_its_server_drops_it(&discord, server, &mine).await;
    for codec in [Codec::Av1, Codec::H265] {
        streams_gpu_codec_until_a_viewer_cant_decode_it(&discord, server, &mine, codec).await;
    }

    streams_av1_with_viewer_fallback_and_encoder_withdrawal(&discord, server, &mine).await;

    post_control(server, "/_control/drop-stream-codec-update", "");
    let sender = StreamSender::start(
        mine.clone(),
        320,
        180,
        30,
        vec![Codec::H265, SEND_CODEC],
        BALANCED,
    )
    .unwrap();
    timeout(WAIT, async {
        while sender.codec() != Some(Codec::H265) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("Discord chose H265 before the encoder failed");
    sender.withdraw(Codec::H265);
    let reason = timeout(WAIT, async {
        loop {
            if let Link::Ended(reason) = sender.link() {
                break reason;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("an unanswered codec update must end the stream");
    assert!(
        reason.contains("Discord did not select a replacement video codec"),
        "{reason}"
    );
    drop(sender);

    discord.pause_stream(&mine.stream_key, true);
    live_where(&mut live, |event| match event {
        Live::StreamUpdated {
            stream_key,
            paused: true,
            ..
        } if stream_key == mine.stream_key => Some(()),
        _ => None,
    })
    .await;
    discord.end_stream(&mine.stream_key);
    snapshot_where(&discord, |snapshot| in_lounge(snapshot) == Some(false)).await;
    call.leave();
    discord.leave(&guild);
    snapshot_where(&discord, |snapshot| in_lounge(snapshot).is_none()).await;
}
