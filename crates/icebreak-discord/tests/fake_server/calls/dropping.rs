use super::*;

/// Address discovery's UDP asks can be lost, on a lossy link or behind a
/// NAT: a call and a stream ask again until the voice server answers, and a
/// stream whose server never answers gives up after five asks, five seconds.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn asks_again_when_address_discovery_is_lost() {
    let Fixture {
        _fake,
        discord,
        server,
        guild,
        lounge,
        bob,
        ..
    } = Fixture::start("asks_again_when_address_discovery_is_lost").await;
    let asks = || -> serde_json::Value {
        serde_json::from_str(&control(server, "GET", "/_control/discovery-drop", "")).unwrap()
    };
    let assigned = discord.join(&guild, &lounge).await.unwrap();
    post_control(server, "/_control/discovery-drop?count=2", "");
    let _call = timeout(
        WAIT,
        Call::connect(&assigned, &guild, &lounge, Arc::new(Quiet)),
    )
    .await
    .expect("timed out connecting to voice")
    .unwrap();
    assert_eq!(asks(), serde_json::json!({"dropped": 2, "answered": 1}));

    // Watching Bob, the stream's first three asks are lost.
    let watched = discord
        .watch(&stream::key(&guild, &lounge, &bob))
        .await
        .unwrap();
    post_control(server, "/_control/discovery-drop?count=3", "");
    let decodes = vec![Codec::H264, Codec::Vp8];
    let again = (watched.clone(), decodes.clone());
    tokio::task::spawn_blocking(move || watch_frames(&again.0, again.1, 3))
        .await
        .unwrap();
    assert_eq!(asks(), serde_json::json!({"dropped": 5, "answered": 2}));

    // A voice server that never answers.
    post_control(server, "/_control/discovery-drop?count=100", "");
    let started = std::time::Instant::now();
    let receiver = StreamReceiver::start(watched, decodes).unwrap();
    let reason = loop {
        assert!(started.elapsed() < WAIT, "{:?}", receiver.link());
        if let Link::Ended(reason) = receiver.link() {
            break reason;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    let took = started.elapsed();
    assert_eq!(
        reason,
        "the voice server didn't answer address discovery, asked 5 times over 5 s"
    );
    assert!(
        (Duration::from_secs(5)..Duration::from_secs(7)).contains(&took),
        "{took:?}"
    );
    assert_eq!(asks(), serde_json::json!({"dropped": 10, "answered": 2}));
}

/// A call's audio, as [`Hearer`] hears it, and why its connection dropped.
#[derive(Default)]
pub(super) struct Dropping {
    pub(super) heard: Hearer,
    pub(super) dropped: std::sync::Mutex<Vec<String>>,
}

impl Listener for Dropping {
    fn tick(&self, voices: &[(u64, &[i16])]) {
        self.heard.tick(voices);
    }
    fn disconnected(&self, reason: &str) {
        self.dropped.lock().unwrap().push(reason.to_owned());
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn two_streams_at_once() {
    let Fixture {
        _fake,
        discord,
        server,
        guild,
        lounge,
        bob,
        ..
    } = Fixture::start("two_streams_at_once").await;
    let assigned = discord.join(&guild, &lounge).await.unwrap();
    let _call = timeout(
        WAIT,
        Call::connect(&assigned, &guild, &lounge, Arc::new(Quiet)),
    )
    .await
    .expect("timed out connecting to voice")
    .unwrap();
    let bobs = stream::key(&guild, &lounge, &bob);
    let carols = control(server, "POST", "/_control/stream-start?user=carol", "");
    let carols = carols.trim();
    // Discord answers each on its own, as a click on Watch all asks at once,
    // and each gets a connection and its pictures while the other's go on.
    let (first, second) = tokio::join!(discord.watch(&bobs), discord.watch(carols));
    let (first, second) = (first.unwrap(), second.unwrap());
    assert_eq!(first.stream_key, bobs);
    assert_eq!(second.stream_key, carols);
    let decodes = || vec![Codec::H264, Codec::Vp8];
    let watching = |watched: icebreak_discord_proto::stream::StreamServer| {
        tokio::task::spawn_blocking(move || watch_frames(&watched, decodes(), 12))
    };
    let (mine, hers) = tokio::join!(watching(first), watching(second.clone()));
    assert_eq!(mine.unwrap().len(), 12);
    assert_eq!(hers.unwrap().len(), 12);
    // One ending leaves the other watched.
    discord.end_stream(&bobs);
    let hers = tokio::task::spawn_blocking(move || watch_frames(&second, decodes(), 12));
    assert_eq!(hers.await.unwrap().len(), 12);
}

/// Joins the Lounge, connecting a call that reports to `listener`.
pub(super) async fn join_lounge(
    fixture: &Fixture,
    listener: Arc<Dropping>,
) -> (icebreak_discord_api::service::VoiceServer, Call) {
    let assigned = fixture
        .discord
        .join(&fixture.guild, &fixture.lounge)
        .await
        .unwrap();
    let call = timeout(
        WAIT,
        Call::connect(&assigned, &fixture.guild, &fixture.lounge, listener),
    )
    .await
    .expect("timed out connecting to voice")
    .unwrap();
    (assigned, call)
}

pub(super) fn voice_recovery(server: &str) -> serde_json::Value {
    serde_json::from_str(&control(server, "GET", "/_control/voice-drop", "")).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn a_call_moves_while_resume_waits_for_an_answer() {
    let fixture = Fixture::start("a_call_moves_while_resume_waits_for_an_answer").await;
    let server = fixture.server;
    let listener = Arc::new(Dropping::default());
    let (_, mut call) = join_lounge(&fixture, listener.clone()).await;
    let mut live = fixture.discord.live();

    post_control(server, "/_control/voice-drop?hold-resume", "");
    until("the voice server received Resume", || {
        voice_recovery(server)["resumes"] == 1
    })
    .await;
    post_control(server, "/_control/voice-move", "");
    let moved = live_where(&mut live, |event| match event {
        Live::VoiceMoved { guild, server } if guild == fixture.guild => Some(server),
        _ => None,
    })
    .await;
    timeout(WAIT, call.move_to(&moved, &fixture.lounge))
        .await
        .expect("an unanswered Resume blocked the move")
        .unwrap();
    assert!(listener.dropped.lock().unwrap().is_empty());
    call.leave();
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn a_terminated_call_does_not_resume() {
    let fixture = Fixture::start("a_terminated_call_does_not_resume").await;
    let listener = Arc::new(Dropping::default());
    let (_, _call) = join_lounge(&fixture, listener.clone()).await;
    post_control(fixture.server, "/_control/voice-drop?code=4022", "");
    until("the call ended or tried to resume", || {
        !listener.dropped.lock().unwrap().is_empty()
            || voice_recovery(fixture.server)["resumes"] != 0
    })
    .await;
    assert_eq!(voice_recovery(fixture.server)["resumes"], 0);
    assert!(listener.dropped.lock().unwrap()[0].contains("4022"));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn a_rate_limited_reconnect_does_not_retry() {
    let fixture = Fixture::start("a_rate_limited_reconnect_does_not_retry").await;
    let listener = Arc::new(Dropping::default());
    let (_, _call) = join_lounge(&fixture, listener.clone()).await;
    post_control(
        fixture.server,
        "/_control/voice-drop?failures=1&rate-limit-reconnect",
        "",
    );
    until("the call ended after hitting the rate limit", || {
        !listener.dropped.lock().unwrap().is_empty()
    })
    .await;
    assert_eq!(voice_recovery(fixture.server)["limited"], 1);
    assert!(listener.dropped.lock().unwrap()[0].contains("429"));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn a_call_follows_a_move_to_another_voice_server() {
    let fixture = Fixture::start("a_call_follows_a_move_to_another_voice_server").await;
    let (discord, server, guild) = (&fixture.discord, fixture.server, &fixture.guild);
    let listener = Arc::new(Dropping::default());
    let (assigned, mut call) = join_lounge(&fixture, listener.clone()).await;
    let mut live = discord.live();
    // Someone drags Alice to Create Room, on another voice server: her
    // voice state says so, the old server closes the call with 4014, and
    // the new server is named just after, as in a user's log.
    let to = discord
        .snapshots()
        .borrow()
        .servers
        .iter()
        .flat_map(|server| &server.voice_channels)
        .find(|found| found.name == "Create Room")
        .map(|found| found.id.clone())
        .unwrap();
    post_control(server, &format!("/_control/voice-move?channel={to}"), "");
    let channel = live_where(&mut live, |event| match event {
        Live::VoiceChannel {
            guild: moved,
            channel,
        } if moved == *guild => Some(channel),
        _ => None,
    })
    .await;
    assert_eq!(channel, to);
    let moved = live_where(&mut live, |event| match event {
        Live::VoiceMoved {
            guild: moved,
            server,
        } if moved == *guild => Some(server),
        _ => None,
    })
    .await;
    assert_eq!(moved.session_id, assigned.session_id);
    // The call waited, and carries on there: Bob's tone comes through.
    timeout(WAIT, call.move_to(&moved, &to))
        .await
        .expect("timed out moving the call")
        .unwrap();
    post_control(server, "/_control/bob-speak", "");
    let bob: u64 = fixture.bob.parse().unwrap();
    until("Bob's tone was heard", || {
        listener
            .heard
            .0
            .lock()
            .unwrap()
            .get(&bob)
            .copied()
            .unwrap_or(0)
            > 3_000
    })
    .await;
    assert!(
        listener.dropped.lock().unwrap().is_empty(),
        "the old server reported a disconnect after a successful move"
    );
    call.leave();
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn a_call_disconnected_from_voice_ends_after_the_grace() {
    let fixture = Fixture::start("a_call_disconnected_from_voice_ends_after_the_grace").await;
    let listener = Arc::new(Dropping::default());
    let (assigned, mut call) = join_lounge(&fixture, listener.clone()).await;
    // Someone disconnects Alice from voice: 4014, and no new server.
    let kicked = std::time::Instant::now();
    post_control(fixture.server, "/_control/voice-kick", "");
    until("the connection closed", || {
        !listener.dropped.lock().unwrap().is_empty()
    })
    .await;
    assert!(kicked.elapsed() >= icebreak_discord_voice_net::voice::MOVE_GRACE);
    let late = call.move_to(&assigned, &fixture.lounge).await.unwrap_err();
    assert_eq!(late.to_string(), "the call has ended");
    let reasons = listener.dropped.lock().unwrap();
    assert_eq!(reasons.len(), 1);
    assert!(reasons[0].contains("4014"));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn follows_the_call_across_rooms_and_clients() {
    let Fixture {
        _fake,
        discord,
        server,
        snapshot,
        guild,
        lounge,
        ..
    } = Fixture::start("follows_the_call_across_rooms_and_clients").await;
    let mut live = discord.live();
    // Joining Create Room, a bot moves Alice to a room it makes, which puts
    // her call on another voice server; Icebreak hears where, and connects there.
    let voice_channel = |snapshot: &Snapshot, name: &str| {
        snapshot
            .servers
            .iter()
            .flat_map(|server| &server.voice_channels)
            .find(|found| found.name == name)
            .map(|found| found.id.clone())
    };
    let create_room = voice_channel(&discord.snapshots().borrow(), "Create Room").unwrap();
    discord.join(&guild, &create_room).await.unwrap();
    let room = live_where(&mut live, |event| match event {
        Live::VoiceChannel {
            guild: moved,
            channel,
        } if moved == guild && channel != lounge && channel != create_room => Some(channel),
        _ => None,
    })
    .await;
    let moved = live_where(&mut live, |event| match event {
        Live::VoiceMoved {
            guild: moved,
            server,
        } if moved == guild => Some(server),
        _ => None,
    })
    .await;
    assert_eq!(moved.token, "fake-voice-token-moved");
    let made = snapshot_where(&discord, |snapshot| {
        voice_channel(snapshot, "Alice's room").is_some()
    })
    .await;
    assert_eq!(voice_channel(&made, "Alice's room"), Some(room.clone()));
    let mut call = timeout(
        WAIT,
        Call::connect(&moved, &guild, &room, std::sync::Arc::new(Quiet)),
    )
    .await
    .expect("timed out connecting to the room")
    .unwrap();
    call.leave();
    discord.leave(&guild);
    let me = snapshot.user_id.clone().unwrap();
    let mine = |me: &str, channel: &str| {
        let (me, channel) = (me.to_owned(), channel.to_owned());
        move |snapshot: &Snapshot| {
            snapshot.voice.get(&channel).and_then(|members| {
                members
                    .iter()
                    .find(|member| member.user_id == me)
                    .map(|member| member.elsewhere)
            })
        }
    };
    snapshot_where(&discord, |snapshot| mine(&me, &room)(snapshot).is_none()).await;

    // Alice joins the Lounge on another client: she shows there as on
    // another client. Joining here takes the call over, with this
    // session's voice session.
    post_control(server, "/_control/elsewhere", "");
    snapshot_where(&discord, |snapshot| {
        mine(&me, &lounge)(snapshot) == Some(true)
    })
    .await;
    let assigned = discord.join(&guild, &lounge).await.unwrap();
    assert_ne!(assigned.session_id, "voice-alice-phone");
    snapshot_where(&discord, |snapshot| {
        mine(&me, &lounge)(snapshot) == Some(false)
    })
    .await;
    // The other client takes it back, which Icebreak hears of; leaving then
    // sends Discord nothing, which would take her out of that call too.
    post_control(server, "/_control/elsewhere", "");
    live_where(&mut live, |event| match event {
        Live::VoiceElsewhere { guild: there } if there == guild => Some(()),
        _ => None,
    })
    .await;
    snapshot_where(&discord, |snapshot| {
        mine(&me, &lounge)(snapshot) == Some(true)
    })
    .await;
    discord.leave(&guild);
    // A presence after it shows the fake had all this session sent before.
    discord.set_status("idle").await.unwrap();
    presence_where(server, |presence| presence["status"] == "idle").await;
    discord.set_status("online").await.unwrap();
    presence_where(server, |presence| presence["status"] == "online").await;
    post_control(server, "/_control/elsewhere?leave", "");
    snapshot_where(&discord, |snapshot| mine(&me, &lounge)(snapshot).is_none()).await;
}
