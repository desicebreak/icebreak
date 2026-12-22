use super::*;

/// Offers the AV1, H265 and H264 encoders in priority order. The fake picks
/// AV1, then H265 for an AV1-incompatible viewer, then AV1 again. Withdrawing
/// AV1 and H265 in turn leaves H264 sending usable frames.
pub(super) async fn streams_av1_with_viewer_fallback_and_encoder_withdrawal(
    discord: &Discord,
    server: &str,
    mine: &icebreak_discord_proto::stream::StreamServer,
) {
    let sender = StreamSender::start(
        mine.clone(),
        320,
        180,
        30,
        vec![Codec::Av1, Codec::H265, Codec::H264],
        BALANCED,
    )
    .unwrap();
    let chosen = |codec| {
        let sender = &sender;
        timeout(WAIT, async move {
            while sender.codec() != Some(codec) {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
    };
    chosen(Codec::Av1).await.expect("Discord chose AV1");
    assert!(sender.take_keyframe_request());
    let initial = wait_for_stream_video(discord, server, &mine.stream_key, |video| {
        video["codec"] == "AV1"
    })
    .await;
    let offers = initial["offers"].as_array().unwrap();
    assert_eq!(
        offers
            .iter()
            .map(|offer| offer["name"].as_str().unwrap())
            .collect::<Vec<_>>(),
        vec!["AV1", "H265", "H264"]
    );
    assert_eq!(
        offers
            .iter()
            .map(|offer| offer["payloadType"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        vec![107, 103, 101]
    );
    assert!(offers.iter().all(|offer| offer["encode"] == true));
    assert_eq!(initial["payloadType"], 107);

    send_recording(&sender, Codec::Av1, 0, 3).await;
    let first_av1 = wait_for_stream_video(discord, server, &mine.stream_key, |video| {
        video["av1Frames"] == 3 && video["retransmitted"].as_u64().unwrap_or(0) >= 1
    })
    .await;
    assert_eq!(first_av1["codec"], "AV1");
    assert_eq!(first_av1["payloadType"], 107);
    assert_eq!(first_av1["frames"], 3);
    assert_eq!(first_av1["av1Frames"], 3);
    assert_eq!(first_av1["av1Markers"], 3);
    assert_eq!(first_av1["av1MalformedPackets"], 0);
    assert_eq!(
        first_av1["av1Packets"], first_av1["av1ValidPackets"],
        "every AV1 RTP payload passed the fake's aggregation/OBU checks"
    );
    assert!(first_av1["av1FragmentedPackets"].as_u64().unwrap() > 0);
    assert!(first_av1["av1Obus"].as_u64().unwrap() > 0);
    assert_eq!(first_av1["lastRtxPayloadType"], 108);
    assert_eq!(first_av1["badRetransmissions"], 0);
    assert_eq!(first_av1["undecryptable"], 0);
    assert_eq!(first_av1["unattached"], 0);
    let av1_packets = first_av1["av1Packets"].as_u64().unwrap();

    post_control(
        server,
        "/_control/stream-viewer?user=bob&decodes=h265,h264",
        "",
    );
    chosen(Codec::H265)
        .await
        .expect("Discord switched to H265 for the incompatible viewer");
    assert!(
        sender.take_keyframe_request(),
        "the fallback codec starts with a keyframe"
    );
    send_recording(&sender, Codec::Av1, 3, 1).await;
    send_recording(&sender, Codec::H265, 3, 3).await;
    let h265 = wait_for_stream_video(discord, server, &mine.stream_key, |video| {
        video["codec"] == "H265" && video["frames"] == 6
    })
    .await;
    assert_eq!(h265["payloadType"], 103);
    assert_eq!(h265["av1Packets"].as_u64().unwrap(), av1_packets);
    assert_eq!(h265["av1MalformedPackets"], 0);
    assert_eq!(
        h265["undecryptable"], 0,
        "the AV1 frame was dropped while H265 was chosen"
    );

    post_control(server, "/_control/stream-viewer?user=bob&stop", "");
    chosen(Codec::Av1)
        .await
        .expect("Discord returned to AV1 after the viewer left");
    assert!(
        sender.take_keyframe_request(),
        "AV1 resumes with a keyframe"
    );
    send_recording(&sender, Codec::Av1, 6, 3).await;
    let av1_again = wait_for_stream_video(discord, server, &mine.stream_key, |video| {
        video["codec"] == "AV1" && video["av1Frames"] == 6
    })
    .await;
    assert_eq!(av1_again["payloadType"], 107);
    assert_eq!(av1_again["frames"], 9);
    assert_eq!(av1_again["av1Markers"], 6);
    assert_eq!(av1_again["av1MalformedPackets"], 0);
    assert_eq!(
        av1_again["av1Packets"], av1_again["av1ValidPackets"],
        "both AV1 bursts passed RTP/OBU validation"
    );
    assert_eq!(av1_again["av1Packets"].as_u64().unwrap(), av1_packets * 2);
    assert!(av1_again["av1FragmentedPackets"].as_u64().unwrap() > 0);
    assert_eq!(av1_again["badRetransmissions"], 0);

    sender.withdraw(Codec::Av1);
    // The withdrawal must reach Discord even if no encoder supplies a frame.
    wait_for_stream_video(discord, server, &mine.stream_key, |video| {
        video["codec"] == "H265"
    })
    .await;
    timeout(WAIT, async {
        while !sender.take_keyframe_request() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the renegotiated H265 stream requests a keyframe");
    send_recording(&sender, Codec::H265, 9, 3).await;
    let h265_after_withdrawal = wait_for_stream_video(discord, server, &mine.stream_key, |video| {
        video["codec"] == "H265" && video["frames"] == 12
    })
    .await;
    assert_eq!(h265_after_withdrawal["payloadType"], 103);
    assert_eq!(
        h265_after_withdrawal["offers"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|offer| offer["encode"] == true)
            .map(|offer| offer["name"].as_str().unwrap())
            .collect::<Vec<_>>(),
        vec!["H265", "H264"]
    );

    sender.withdraw(Codec::H265);
    wait_for_stream_video(discord, server, &mine.stream_key, |video| {
        video["codec"] == "H264"
    })
    .await;
    timeout(WAIT, async {
        while !sender.take_keyframe_request() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the renegotiated H264 stream requests a keyframe");
    send_recording(&sender, Codec::H264, 12, 3).await;
    let h264 = wait_for_stream_video(discord, server, &mine.stream_key, |video| {
        video["codec"] == "H264" && video["frames"] == 15
    })
    .await;
    assert_eq!(h264["payloadType"], 101);
    let encodable: Vec<_> = h264["offers"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|offer| offer["encode"] == true)
        .map(|offer| offer["name"].as_str().unwrap())
        .collect();
    assert_eq!(encodable, vec!["H264"]);
    assert_eq!(
        h264["keyframes"].as_u64().unwrap(),
        h265_after_withdrawal["keyframes"].as_u64().unwrap() + 1
    );
    assert_eq!(h264["undecryptable"], 0);
    assert_eq!(h264["unattached"], 0);
}

/// Tells the fake which codec Bob streams in.
pub(super) fn stream_codec(server: &str, codec: &str) {
    post_control(server, "/_control/stream-codec", codec);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn call_reconnects_after_a_voice_server_restart() {
    let Fixture {
        _fake,
        discord,
        server,
        guild,
        lounge,
        ..
    } = Fixture::start("call_reconnects_after_a_voice_server_restart").await;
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

    // A restarting server rejects both the resume and the first fresh connection.
    post_control(server, "/_control/voice-drop?failures=2", "");
    until("the call identified again", || {
        let identifies: Vec<String> =
            serde_json::from_str(&control(server, "GET", "/_control/voice-identifies", ""))
                .unwrap();
        identifies == [assigned.token.as_str(), assigned.token.as_str()]
    })
    .await;
    say(&microphone, 15).await;
    until("audio went out after reconnecting", || {
        call_audio(server, &assigned.token)["packets"]
            .as_u64()
            .unwrap_or(0)
            >= 10
    })
    .await;
    track.pause().unwrap();
    call.leave();
}
