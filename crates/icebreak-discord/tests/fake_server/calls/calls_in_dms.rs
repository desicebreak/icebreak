use super::*;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn calls_in_dms() {
    let Fixture {
        _fake,
        discord,
        server,
        snapshot,
        bob,
        ..
    } = Fixture::start("calls_in_dms").await;
    let mut live = discord.live();
    let me = snapshot.user_id.clone().unwrap();
    // A DM call: Alice starts one with Bob, connecting with the DM for the
    // server, and rings him; he answers.
    let dm = discord
        .snapshots()
        .borrow()
        .conversations
        .iter()
        .find(|conversation| conversation.person.as_deref() == Some(bob.as_str()))
        .unwrap()
        .id
        .clone();
    let assigned = discord.join(PRIVATE, &dm).await.unwrap();
    let mut call = timeout(
        WAIT,
        Call::connect(&assigned, PRIVATE, &dm, std::sync::Arc::new(Quiet)),
    )
    .await
    .expect("timed out connecting to the DM call")
    .unwrap();
    let started = live_where(&mut live, |event| match event {
        Live::Created(message) if message.channel_id == dm => Some(message),
        _ => None,
    })
    .await;
    assert_eq!(started.system.as_deref(), Some("started a call."));
    let in_call = |snapshot: &Snapshot| -> Vec<String> {
        snapshot
            .voice
            .get(&dm)
            .into_iter()
            .flatten()
            .map(|member| member.name.clone())
            .collect()
    };
    let ringing = |snapshot: &Snapshot| -> Vec<String> {
        snapshot
            .conversations
            .iter()
            .find(|conversation| conversation.id == dm)
            .map(|conversation| {
                conversation
                    .ringing
                    .iter()
                    .map(|person| person.user_id.clone())
                    .collect()
            })
            .unwrap_or_default()
    };
    snapshot_where(&discord, |snapshot| in_call(snapshot) == ["Alice"]).await;
    assert!(discord.ring(&dm).await.unwrap(), "Bob is a friend");
    snapshot_where(&discord, |snapshot| ringing(snapshot) == [bob.clone()]).await;
    snapshot_where(&discord, |snapshot| {
        in_call(snapshot) == ["Alice", "Bob"] && ringing(snapshot).is_empty()
    })
    .await;
    cameras_in_call(
        server,
        &discord,
        &mut call,
        (PRIVATE, &dm, &format!("call-token-{dm}")),
        bob.parse().unwrap(),
    )
    .await;

    let regions = discord.voice_regions(None).await.unwrap();
    assert!(regions.iter().any(|region| region.id == "us-east"));
    discord.set_call_region(&dm, "us-east").await.unwrap();
    snapshot_where(&discord, |snapshot| {
        snapshot.conversations.iter().any(|conversation| {
            conversation.id == dm && conversation.call_region.as_deref() == Some("us-east")
        })
    })
    .await;

    // Going live in a DM call names the stream by the call.
    let mine = discord.go_live(PRIVATE, &dm).await.unwrap();
    assert_eq!(mine.stream_key, format!("call:{dm}:{me}"));
    assert_eq!(
        stream::parse(&mine.stream_key),
        Some((PRIVATE, dm.as_str(), me.as_str()))
    );
    discord.end_stream(&mine.stream_key);
    call.leave();
    discord.leave(PRIVATE);
    snapshot_where(&discord, |snapshot| in_call(snapshot) == ["Bob"]).await;
    post_control(server, "/_control/hang-up", "");
    snapshot_where(&discord, |snapshot| !snapshot.voice.contains_key(&dm)).await;
    let ended = live_where(&mut live, |event| match event {
        Live::Updated(message) if message.id == started.id => Some(message),
        _ => None,
    })
    .await;
    assert_eq!(
        ended.system.as_deref(),
        Some("started a call that lasted a few seconds.")
    );

    // Bob calls Alice, and she declines; he stays until he hangs up.
    post_control(server, "/_control/call", "");
    snapshot_where(&discord, |snapshot| {
        in_call(snapshot) == ["Bob"] && ringing(snapshot) == [me.clone()]
    })
    .await;
    discord.decline(&dm).await.unwrap();
    snapshot_where(&discord, |snapshot| ringing(snapshot).is_empty()).await;
    assert_eq!(in_call(&discord.snapshots().borrow()), ["Bob"]);
    post_control(server, "/_control/hang-up", "");
    snapshot_where(&discord, |snapshot| !snapshot.voice.contains_key(&dm)).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn lists_who_the_voice_server_says_is_in_the_call() {
    let fixture = Fixture::start("lists_who_the_voice_server_says_is_in_the_call").await;
    let (discord, server, guild, lounge) = (
        &fixture.discord,
        fixture.server,
        &fixture.guild,
        &fixture.lounge,
    );
    let (_, mut call) = join_lounge(&fixture, Arc::new(Dropping::default())).await;
    let connected = call.connected();
    // Someone the gateway never reported connects, as op 11 says; Icebreak
    // passes who is connected on, as its call does, and they're listed.
    let stranger = 777_000_000_000_000_001_u64;
    post_control(
        server,
        &format!("/_control/voice-clients?user={stranger}"),
        "",
    );
    until("the voice server named them", || {
        connected.read().1.contains(&stranger)
    })
    .await;
    discord.heard_in_call(guild, lounge, &connected.read().1);
    let listed = |snapshot: &Snapshot| {
        snapshot.voice.get(lounge.as_str()).is_some_and(|members| {
            members.iter().any(|member| {
                member.user_id == stranger.to_string() && member.name == "Discord user"
            })
        })
    };
    snapshot_where(discord, listed).await;
    // They leave, as op 13 says.
    post_control(
        server,
        &format!("/_control/voice-clients?user={stranger}&left"),
        "",
    );
    until("the voice server said they left", || {
        !connected.read().1.contains(&stranger)
    })
    .await;
    discord.heard_in_call(guild, lounge, &connected.read().1);
    snapshot_where(discord, |snapshot| !listed(snapshot)).await;
    call.leave();
}
