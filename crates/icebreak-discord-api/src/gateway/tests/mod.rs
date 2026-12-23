use super::*;

use tokio::net::TcpListener;

use tokio_tungstenite::tungstenite::protocol::CloseFrame;

mod heartbeats_go_while;

thread_local! {
    /// The network of the test running on this thread.
    pub(super) static NETWORK: link::Signal = link::Signal::default();
}

/// Discord's gateway, played in the test.
struct Discord {
    listener: TcpListener,
    url: String,
}

impl Discord {
    async fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("ws://{}", listener.local_addr().unwrap());
        Self { listener, url }
    }

    /// Takes the next connection, greeting it with a heartbeat interval.
    async fn accept(&self, interval: Duration) -> Peer {
        let (stream, _) = self.listener.accept().await.unwrap();
        let socket = tokio_tungstenite::accept_async(stream).await.unwrap();
        let mut peer = Peer {
            socket,
            sequence: 0,
            heartbeats: 0,
        };
        let interval = u64::try_from(interval.as_millis()).unwrap();
        peer.send(json!({"op": HELLO, "d": {"heartbeat_interval": interval}}))
            .await;
        peer
    }

    /// A session that's READY, with the connection Discord holds.
    async fn session(&self, interval: Duration, limiter: Limiter) -> (Gateway, Peer) {
        let mut reconnects = Reconnects::default();
        let (connected, peer) = tokio::join!(
            Gateway::connect_to(
                &self.url,
                "token",
                json!({}),
                json!({"guild_versions": {}}),
                &mut reconnects,
                limiter,
            ),
            async {
                let mut peer = self.accept(interval).await;
                assert_eq!(peer.command().await["op"], IDENTIFY);
                let ready = json!({"session_id": "session", "resume_gateway_url": self.url});
                peer.dispatch("READY", ready).await;
                peer
            },
        );
        let (gateway, ready) = connected.unwrap();
        assert_eq!(ready["session_id"], "session");
        (gateway, peer)
    }
}

#[tokio::test]
async fn voice_joins_send_ready_regions_in_order_when_available() {
    let discord = Discord::new().await;
    for (ranking, expected) in [
        (
            json!(["rotterdam", "us-east"]),
            Some(json!(["rotterdam", "us-east"])),
        ),
        (Value::Null, None),
    ] {
        let (connected, mut peer) =
            tokio::join!(Gateway::connect_at(&discord.url, json!({})), async {
                let mut peer = discord.accept(SLOW_HEARTBEAT).await;
                assert_eq!(peer.command().await["op"], IDENTIFY);
                let mut ready = json!({"session_id": "session"});
                if !ranking.is_null() {
                    ready["geo_ordered_rtc_regions"] = ranking;
                }
                peer.dispatch("READY", ready).await;
                peer
            },);
        let (mut gateway, _) = connected.unwrap();
        for guild in [Some("10"), None] {
            gateway.join_voice(guild, "20").await.unwrap();
            let join = peer.command().await;
            assert_eq!(join["op"], VOICE_STATE_UPDATE);
            assert_eq!(join["d"]["guild_id"], json!(guild));
            assert_eq!(join["d"]["channel_id"], "20");
            assert_eq!(join["d"].get("preferred_regions"), expected.as_ref());
            assert_eq!(
                join["d"]["preferred_region"].as_str(),
                expected.as_ref().and_then(|regions| regions[0].as_str())
            );
            // Discord's client names them on every update in a channel,
            // and not when leaving.
            for channel in [Some("20"), None] {
                gateway
                    .update_voice_state(guild, channel, false, false, false)
                    .await
                    .unwrap();
                let update = peer.command().await;
                assert_eq!(update["d"]["channel_id"], json!(channel));
                let kept = expected.as_ref().filter(|_| channel.is_some());
                assert_eq!(update["d"].get("preferred_regions"), kept);
                assert_eq!(
                    update["d"].get("preferred_region").is_some(),
                    kept.is_some()
                );
            }
        }
    }
}

#[tokio::test]
async fn dispatch_moves_the_payload_without_copying_it() {
    let discord = Discord::new().await;
    let (socket, _peer) = tokio::join!(open(&discord.url), discord.accept(SLOW_HEARTBEAT));
    let mut connection = Connection {
        socket: socket.unwrap(),
        inflater: Inflater::default(),
        sequence: None,
        interval: SLOW_HEARTBEAT,
        next_heartbeat: Instant::now(),
        acked: true,
        token: "token".into(),
        session_id: None,
        resume_url: None,
        limiter: limiter(),
        presences: Limiter::new(PRESENCE_LIMIT, presence_window()),
        presence: None,
        resumes: 0,
    };
    let message = json!({
        "op": DISPATCH,
        "s": 2,
        "t": "READY_SUPPLEMENTAL",
        "d": { "large": "x".repeat(1024 * 1024) },
    });
    let address = message["d"]["large"].as_str().unwrap().as_ptr();
    let dispatch = connection.handle(message).await.unwrap().unwrap();
    assert_eq!(dispatch.data["large"].as_str().unwrap().as_ptr(), address);
    assert_eq!(connection.sequence, Some(2));
}

/// One connection, from Discord's side.
struct Peer {
    socket: WebSocketStream<TcpStream>,
    sequence: u64,
    /// Heartbeats received and acknowledged.
    heartbeats: usize,
}

impl Peer {
    async fn send(&mut self, message: Value) {
        self.socket
            .send(Message::text(message.to_string()))
            .await
            .unwrap();
    }

    async fn dispatch(&mut self, name: &str, data: Value) {
        self.sequence += 1;
        let message = json!({"op": DISPATCH, "s": self.sequence, "t": name, "d": data});
        self.send(message).await;
    }

    async fn close(&mut self, code: u16) {
        let frame = CloseFrame {
            code: CloseCode::from(code),
            reason: "test".into(),
        };
        self.socket.close(Some(frame)).await.unwrap();
    }

    /// The next command other than a heartbeat; heartbeats are
    /// acknowledged and counted.
    async fn command(&mut self) -> Value {
        loop {
            let message = timeout(Duration::from_secs(5), self.socket.next())
                .await
                .expect("Icebreak sent nothing")
                .expect("Icebreak closed the connection")
                .unwrap();
            let Message::Text(text) = message else {
                continue;
            };
            let command: Value = serde_json::from_str(&text).unwrap();
            if command["op"] != HEARTBEAT {
                return command;
            }
            self.heartbeats += 1;
            self.send(json!({"op": HEARTBEAT_ACK})).await;
        }
    }
}

const SLOW_HEARTBEAT: Duration = Duration::from_secs(40);

fn limiter() -> Limiter {
    Limiter::new(SEND_LIMIT, SEND_WINDOW)
}

async fn next(gateway: &mut Gateway) -> Result<Dispatch> {
    timeout(Duration::from_secs(5), gateway.next())
        .await
        .expect("no event came")
}

#[tokio::test]
async fn resumes_a_lost_connection_where_it_left_off() {
    let discord = Discord::new().await;
    let (mut gateway, mut peer) = discord.session(SLOW_HEARTBEAT, limiter()).await;
    peer.dispatch("MESSAGE_CREATE", json!({"id": "1"})).await;
    assert_eq!(
        next(&mut gateway).await.unwrap().event,
        Event::MessageCreate
    );

    // The connection drops without a close frame.
    drop(peer);
    let mut peer = discord.accept(SLOW_HEARTBEAT).await;
    let resume = peer.command().await;
    assert_eq!(resume["op"], RESUME);
    assert_eq!(resume["d"]["session_id"], "session");
    assert_eq!(resume["d"]["seq"], 2, "READY, then the message");
    peer.sequence = 2;
    peer.dispatch("MESSAGE_CREATE", json!({"id": "2"})).await;
    peer.dispatch("RESUMED", json!({})).await;
    let missed = next(&mut gateway).await.unwrap();
    assert_eq!(missed.data["id"], "2");
    assert_eq!(next(&mut gateway).await.unwrap().event, Event::Resumed);

    // Commands go on the new connection.
    gateway.subscribe("guild", None).await.unwrap();
    assert_eq!(peer.command().await["op"], GUILD_SUBSCRIPTIONS_BULK);

    // Discord's RECONNECT resumes too.
    peer.send(json!({"op": RECONNECT})).await;
    let mut peer = discord.accept(SLOW_HEARTBEAT).await;
    assert_eq!(peer.command().await["op"], RESUME);
}

#[tokio::test]
async fn resumes_or_ends_an_invalid_session_as_discord_says() {
    let discord = Discord::new().await;
    let (mut gateway, mut peer) = discord.session(SLOW_HEARTBEAT, limiter()).await;
    peer.send(json!({"op": INVALID_SESSION, "d": true})).await;
    let mut peer = discord.accept(SLOW_HEARTBEAT).await;
    assert_eq!(peer.command().await["op"], RESUME);

    // Discord won't resume it: the session ends, to identify again.
    peer.send(json!({"op": INVALID_SESSION, "d": false})).await;
    let error = next(&mut gateway).await.err().unwrap();
    assert!(error.downcast_ref::<Invalidated>().is_some(), "{error:#}");
    // Later commands say why.
    let error = gateway.subscribe("guild", None).await.unwrap_err();
    assert!(error.to_string().contains("stopped"), "{error:#}");
}

#[test]
fn close_codes_resume_identify_again_or_end() {
    let closed = |code| Closed {
        code,
        reason: String::new(),
    };
    for code in [1000, 1001, 1006, 4000, 4001, 4002, 4003, 4005, 4008] {
        assert!(!closed(code).ends_session(), "{code} resumes");
    }
    for code in [4007, 4009] {
        assert!(closed(code).ends_session(), "{code} identifies again");
        assert!(!closed(code).is_final(), "{code} identifies again");
    }
    for code in [4004, 4010, 4011, 4012, 4013, 4014] {
        assert!(closed(code).is_final(), "{code} stops");
    }
}

#[tokio::test]
async fn close_codes_reach_the_session_when_it_cant_resume() {
    let discord = Discord::new().await;

    // A close that resumes.
    let (mut gateway, mut peer) = discord.session(SLOW_HEARTBEAT, limiter()).await;
    peer.close(4000).await;
    let mut peer = discord.accept(SLOW_HEARTBEAT).await;
    assert_eq!(peer.command().await["op"], RESUME);

    // A timed out session identifies again.
    peer.close(4009).await;
    let error = next(&mut gateway).await.err().unwrap();
    let closed = error.downcast_ref::<Closed>().expect("closed");
    assert_eq!(closed.code, 4009);
    assert!(!closed.is_final());

    // A refused login stops.
    let (mut gateway, mut peer) = discord.session(SLOW_HEARTBEAT, limiter()).await;
    peer.close(4004).await;
    let error = next(&mut gateway).await.err().unwrap();
    assert!(error.downcast_ref::<Closed>().is_some_and(Closed::is_final));
}

#[tokio::test]
async fn a_session_that_cant_resume_ends_after_a_few_tries() {
    let discord = Discord::new().await;
    let (mut gateway, peer) = discord.session(SLOW_HEARTBEAT, limiter()).await;
    drop(peer);
    // The first try goes at once and is refused; the rest find no answer.
    let mut peer = discord.accept(SLOW_HEARTBEAT).await;
    assert_eq!(peer.command().await["op"], RESUME);
    drop(peer);
    drop(discord);
    let error = timeout(Duration::from_secs(20), gateway.next())
        .await
        .expect("the session still waits")
        .err()
        .unwrap();
    assert!(
        format!("{error:#}").contains("could not resume"),
        "{error:#}"
    );
}

#[tokio::test]
async fn opening_and_hello_time_out() {
    // A server that takes the connection and says nothing.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}", listener.local_addr().unwrap());
    let silent = tokio::spawn(async move {
        let (_stream, _) = listener.accept().await.unwrap();
        std::future::pending::<()>().await;
    });
    let started = Instant::now();
    let error = Gateway::connect_to(
        &url,
        "",
        json!({}),
        json!({"guild_versions": {}}),
        &mut Reconnects::default(),
        limiter(),
    )
    .await
    .err()
    .unwrap();
    assert!(error.to_string().contains("didn't answer"), "{error:#}");
    assert!(started.elapsed() < IO_TIMEOUT * 2);
    silent.abort();

    // One that opens it and never greets.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}", listener.local_addr().unwrap());
    let silent = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let _socket = tokio_tungstenite::accept_async(stream).await.unwrap();
        std::future::pending::<()>().await;
    });
    let error = Gateway::connect_to(
        &url,
        "",
        json!({}),
        json!({"guild_versions": {}}),
        &mut Reconnects::default(),
        limiter(),
    )
    .await
    .err()
    .unwrap();
    assert!(error.to_string().contains("didn't greet"), "{error:#}");
    silent.abort();
}

#[test]
fn the_limiter_holds_commands_past_the_limit() {
    let mut limiter = Limiter::new(2, Duration::from_secs(1));
    let now = Instant::now();
    assert_eq!(limiter.free_at(now), now);
    limiter.sent.push_back(now);
    assert_eq!(limiter.free_at(now), now);
    limiter.sent.push_back(now + Duration::from_millis(100));
    assert_eq!(limiter.free_at(now), now + Duration::from_secs(1));
    let later = now + Duration::from_secs(1);
    assert_eq!(limiter.free_at(later), later, "the oldest one aged out");
    assert_eq!(limiter.sent.len(), 1);
}
