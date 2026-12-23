use super::*;

#[tokio::test]
pub(super) async fn heartbeats_go_while_commands_wait_for_the_limit() {
    let discord = Discord::new().await;
    let window = Duration::from_millis(800);
    let interval = Duration::from_millis(100);
    // IDENTIFY took one of the two.
    let (mut gateway, mut peer) = discord.session(interval, Limiter::new(2, window)).await;
    let started = Instant::now();
    for guild in ["a", "b", "c"] {
        gateway.subscribe(guild, None).await.unwrap();
    }
    assert!(
        started.elapsed() < Duration::from_millis(50),
        "sending waits"
    );

    let first = peer.command().await;
    assert_eq!(first["d"]["subscriptions"]["a"]["typing"], true);
    let heartbeats = peer.heartbeats;
    let second = peer.command().await;
    assert!(second["d"]["subscriptions"]["b"].is_object());
    assert!(
        started.elapsed() >= window / 2,
        "the second waited for IDENTIFY's to age out"
    );
    assert!(
        peer.heartbeats >= heartbeats + 2,
        "{} heartbeats went meanwhile",
        peer.heartbeats - heartbeats
    );
    let third = peer.command().await;
    assert!(third["d"]["subscriptions"]["c"].is_object());

    // The connection stayed up through it all.
    peer.dispatch("TYPING_START", json!({})).await;
    assert_eq!(next(&mut gateway).await.unwrap().event, Event::TypingStart);

    // An event Icebreak doesn't know passes through by name, with its data.
    peer.dispatch("GUILD_AUDIT_LOG_ENTRY_CREATE", json!({"id": "7"}))
        .await;
    let other = next(&mut gateway).await.unwrap();
    assert_eq!(
        other.event,
        Event::Other("GUILD_AUDIT_LOG_ENTRY_CREATE".into())
    );
    assert_eq!(other.data["id"], "7");
}

#[tokio::test]
pub(super) async fn unanswered_heartbeats_resume_the_session() {
    let discord = Discord::new().await;
    let interval = Duration::from_millis(100);
    let (_gateway, mut peer) = discord.session(interval, limiter()).await;
    let heartbeat = timeout(Duration::from_secs(5), peer.socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert!(heartbeat.to_text().unwrap().contains(r#""op":1"#));
    // No acknowledgement: by the next one, Icebreak connects again.
    let mut peer = discord.accept(SLOW_HEARTBEAT).await;
    assert_eq!(peer.command().await["op"], RESUME);
}

#[test]
pub(super) fn reconnects_wait_longer_until_a_session_holds() {
    let mut reconnects = Reconnects::default();
    let lost = anyhow!("lost");
    let between = |wait: Duration, low: u64, high: u64| {
        assert!(
            wait >= Duration::from_millis(low) && wait <= Duration::from_millis(high),
            "{wait:?} not in {low}..={high} ms"
        );
    };
    between(reconnects.wait(&lost, None), 1_000, 2_000);
    between(reconnects.wait(&lost, None), 2_000, 4_000);
    // A session that ended within the minute doesn't start over.
    between(
        reconnects.wait(&lost, Some(Duration::from_secs(5))),
        4_000,
        8_000,
    );
    for _ in 0..10 {
        reconnects.wait(&lost, Some(Duration::from_secs(5)));
    }
    between(reconnects.wait(&lost, None), 30_000, 60_000);
    // One that held for a minute does.
    between(reconnects.wait(&lost, Some(STABLE)), 1_000, 2_000);

    // Ended sessions wait Discord's one to five seconds at first, then
    // longer.
    let mut reconnects = Reconnects::default();
    let invalidated = anyhow::Error::new(Invalidated);
    between(
        reconnects.wait(&invalidated, Some(Duration::ZERO)),
        1_000,
        5_000,
    );
    // 4, 8 and 16 s.
    for _ in 0..3 {
        reconnects.wait(&invalidated, Some(Duration::ZERO));
    }
    between(
        reconnects.wait(&invalidated, Some(Duration::ZERO)),
        16_000,
        32_000,
    );
}

#[test]
pub(super) fn identifies_stop_at_the_hourly_limit() {
    let mut reconnects = Reconnects::default();
    let now = Instant::now();
    for minute in 0..IDENTIFY_LIMIT as u64 {
        reconnects
            .identify(now + Duration::from_secs(minute * 60))
            .unwrap();
    }
    let refused = reconnects
        .identify(now + Duration::from_secs(30 * 60))
        .unwrap_err();
    assert!(refused.downcast_ref::<TooManyIdentifies>().is_some());
    // An hour after the first, one more may go.
    reconnects.identify(now + IDENTIFY_WINDOW).unwrap();
    assert!(reconnects.identify(now + IDENTIFY_WINDOW).is_err());
}

#[tokio::test]
pub(super) async fn a_new_network_is_tried_at_once_and_resumed_on_if_silent() {
    let discord = Discord::new().await;
    let (_gateway, mut peer) = discord.session(SLOW_HEARTBEAT, limiter()).await;
    NETWORK.with(link::Signal::available);
    // A heartbeat long before its time, and no answer to it.
    let heartbeat = timeout(Duration::from_secs(2), peer.socket.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert!(heartbeat.to_text().unwrap().contains(r#""op":1"#));
    let mut peer = discord.accept(SLOW_HEARTBEAT).await;
    assert_eq!(peer.command().await["op"], RESUME);
}

#[tokio::test]
pub(super) async fn connecting_counts_its_identify() {
    let discord = Discord::new().await;
    let mut reconnects = Reconnects::default();
    let now = Instant::now();
    for _ in 0..IDENTIFY_LIMIT {
        reconnects.identify(now).unwrap();
    }
    let accept = async {
        // Icebreak opens the connection, then sends nothing.
        let mut peer = discord.accept(SLOW_HEARTBEAT).await;
        timeout(Duration::from_millis(200), peer.socket.next()).await
    };
    let (connected, sent) = tokio::join!(
        Gateway::connect_to(
            &discord.url,
            "",
            json!({}),
            json!({"guild_versions": {}}),
            &mut reconnects,
            limiter(),
        ),
        accept,
    );
    let error = connected.err().unwrap();
    assert!(
        error.downcast_ref::<TooManyIdentifies>().is_some(),
        "{error:#}"
    );
    assert!(
        !matches!(sent, Ok(Some(Ok(Message::Text(_))))),
        "no IDENTIFY went"
    );
}

/// A profile's presence is asked for as Discord's client asks: the
/// member by id, with `presences` and a nonce.
#[tokio::test]
pub(super) async fn a_presence_request_asks_for_presences() {
    let discord = Discord::new().await;
    let (mut gateway, mut peer) = discord.session(SLOW_HEARTBEAT, limiter()).await;
    gateway
        .request_members("a", &["7".to_owned()], Some("n"), true)
        .await
        .unwrap();
    let sent = peer.command().await;
    assert_eq!(sent["op"], REQUEST_GUILD_MEMBERS);
    assert_eq!(sent["d"]["presences"], true);
    assert_eq!(sent["d"]["user_ids"], json!(["7"]));
    assert_eq!(sent["d"]["nonce"], "n");
}

#[tokio::test]
pub(super) async fn member_requests_wait_as_long_as_discord_asks() {
    let discord = Discord::new().await;
    let (mut gateway, mut peer) = discord.session(SLOW_HEARTBEAT, limiter()).await;
    let users = ["1".to_owned()];
    gateway
        .request_members("a", &users, None, false)
        .await
        .unwrap();
    assert_eq!(peer.command().await["op"], REQUEST_GUILD_MEMBERS);

    peer.dispatch(
        "RATE_LIMITED",
        json!({"opcode": REQUEST_GUILD_MEMBERS, "retry_after": 30.5, "meta": {"guild_id": "a"}}),
    )
    .await;
    assert_eq!(next(&mut gateway).await.unwrap().event, Event::RateLimited);
    assert!(gateway.members_held("a"));
    assert!(!gateway.members_held("b"));

    // Server a's request is held back; b's goes.
    gateway
        .request_members("a", &users, None, false)
        .await
        .unwrap();
    gateway.search_members("a", "bo", 10, "n").await.unwrap();
    gateway
        .request_members("b", &users, None, false)
        .await
        .unwrap();
    assert_eq!(peer.command().await["d"]["guild_id"], json!(["b"]));
}

#[tokio::test]
pub(super) async fn presence_updates_keep_to_discords_limit_and_the_latest_goes() {
    let discord = Discord::new().await;
    let (mut gateway, mut peer) = discord.session(SLOW_HEARTBEAT, limiter()).await;
    for n in 0..PRESENCE_LIMIT {
        gateway.update_presence(json!({"n": n})).await.unwrap();
        assert_eq!(peer.command().await["d"]["n"], n);
    }
    // Past the limit, the later replaces the earlier while both wait.
    let held = Instant::now();
    gateway.update_presence(json!({"n": "held"})).await.unwrap();
    gateway
        .update_presence(json!({"n": "latest"}))
        .await
        .unwrap();
    assert_eq!(peer.command().await["d"]["n"], "latest");
    assert!(held.elapsed() >= presence_window() / 2);
}

/// Compresses payloads as Discord's gateway does, sharing one stream.
pub(super) fn deflated(zlib: &mut flate2::Compress, payload: &Value) -> Vec<u8> {
    let input = payload.to_string();
    let mut out = Vec::with_capacity(input.len() + 64);
    zlib.compress_vec(input.as_bytes(), &mut out, flate2::FlushCompress::Sync)
        .unwrap();
    assert!(out.ends_with(&FLUSHED));
    out
}

#[test]
pub(super) fn inflates_payloads_sharing_one_stream() {
    let mut zlib = flate2::Compress::new(flate2::Compression::default(), true);
    let mut inflater = Inflater::default();
    let hello = json!({"op": HELLO, "d": {"heartbeat_interval": 41250}});
    let first = deflated(&mut zlib, &hello);
    assert_eq!(inflater.push(&first).unwrap(), Some(hello));

    // A large payload, split across messages, refers back to the first.
    let ready =
        json!({"op": DISPATCH, "t": "READY", "d": {"guilds": vec!["heartbeat_interval"; 20_000]}});
    let second = deflated(&mut zlib, &ready);
    let (start, end) = second.split_at(second.len() / 2);
    assert_eq!(inflater.push(start).unwrap(), None);
    assert_eq!(inflater.push(end).unwrap(), Some(ready));
    assert_eq!(inflater.inflated.capacity(), 0, "a large buffer stays");

    assert!(inflater.push(b"not zlib\x00\x00\xff\xff").is_err());
}
