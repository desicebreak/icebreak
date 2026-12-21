use super::*;

#[test]
fn plain_websockets_only_on_this_machine() {
    assert_eq!(
        gateway_url("c-ams.discord.media:443").unwrap().as_str(),
        "wss://c-ams.discord.media/?v=8"
    );
    assert_eq!(
        gateway_url("ws://127.0.0.1:9/voice").unwrap().as_str(),
        "ws://127.0.0.1:9/voice/?v=8"
    );
    assert!(gateway_url("ws://example.com/voice").is_err());
}

/// As version 8 sends them: `seq` after `d`.
#[test]
fn reads_daves_json_messages() {
    let read = |text: &str| {
        let value: Value = serde_json::from_str(text).unwrap();
        dave_json(value["op"].as_u64().unwrap(), &value["d"])
    };
    assert!(matches!(
        read(r#"{"op":22,"d":{"transition_id":7},"seq":12}"#),
        Some(Event::DaveExecuteTransition(execute)) if execute.transition_id == 7
    ));
    assert!(matches!(
        read(r#"{"op":21,"d":{"transition_id":7,"protocol_version":1},"seq":12}"#),
        Some(Event::DavePrepareTransition(prepare)) if prepare.transition_id == 7
    ));
    assert!(matches!(
        read(r#"{"op":24,"d":{"epoch":1,"protocol_version":1},"seq":3}"#),
        Some(Event::DavePrepareEpoch(prepare)) if prepare.epoch == 1
    ));
    assert!(matches!(
        read(r#"{"op":11,"d":{"user_ids":["1","2"]},"seq":3}"#),
        Some(Event::ClientsConnect(connect)) if connect.user_ids.len() == 2
    ));
    assert!(matches!(
        read(r#"{"op":13,"d":{"user_id":"1"},"seq":3}"#),
        Some(Event::ClientDisconnect(disconnect)) if disconnect.user_id.0 == 1
    ));
    assert!(read(r#"{"op":5,"d":{"user_id":"1","ssrc":2},"seq":3}"#).is_none());
}

/// Who joins and leaves reaches DAVE and the call both; the call's list
/// of who's there missed everyone who left while it heard only DAVE.
#[test]
fn joins_and_leaves_reach_dave_and_the_call() {
    let joined = Incoming::text(11, json!({"user_ids": ["1", "2"]}));
    assert!(matches!(
        joined,
        Incoming::Roster(11, data, Event::ClientsConnect(_)) if data["user_ids"][1] == "2"
    ));
    let left = Incoming::text(13, json!({"user_id": "1"}));
    assert!(matches!(
        left,
        Incoming::Roster(13, data, Event::ClientDisconnect(_)) if data["user_id"] == "1"
    ));
    assert!(matches!(
        Incoming::text(22, json!({"transition_id": 7})),
        Incoming::Dave(_)
    ));
    assert!(matches!(
        Incoming::text(5, json!({"user_id": "1", "ssrc": 2})),
        Incoming::Json(5, _)
    ));
}

#[test]
fn reads_binary_messages_after_their_sequence_number() {
    // Sequence 5, op 30 (a welcome) for transition 4.
    let (seq, event) = binary(&[0, 5, 30, 0, 4, 1, 2, 3]).unwrap();
    assert_eq!(seq, 5);
    assert!(
        matches!(&event, Event::DaveMlsWelcome(welcome) if welcome.transition_id == 4 && welcome.welcome == [1, 2, 3]),
        "{event:?}"
    );
    assert!(binary(&[0]).is_err());
}

/// A voice server on this machine that passes over the first `lost`
/// asks, then answers each later one after a stray and a short packet.
/// Returns its socket's address and the asks it got.
async fn voice_server(lost: usize) -> (std::net::SocketAddr, std::sync::Arc<Mutex<usize>>) {
    let server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let address = server.local_addr().unwrap();
    let asks = std::sync::Arc::new(Mutex::new(0));
    let counted = asks.clone();
    tokio::spawn(async move {
        let mut packet = [0u8; 74];
        loop {
            let (length, from) = server.recv_from(&mut packet).await.unwrap();
            assert_eq!(length, 74);
            assert_eq!(packet[..8], [0, 1, 0, 70, 0, 0, 0, 7]);
            *lock(&counted) += 1;
            if *lock(&counted) <= lost {
                continue;
            }
            server.send_to(&[0x80, 0x78, 0, 1], from).await.unwrap();
            let mut stray = packet;
            stray[1] = 9;
            server.send_to(&stray, from).await.unwrap();
            let mut answer = [0u8; 74];
            answer[..8].copy_from_slice(&[0, 2, 0, 70, 0, 0, 0, 7]);
            answer[8..19].copy_from_slice(b"203.0.113.5");
            answer[72..].copy_from_slice(&50_000u16.to_be_bytes());
            server.send_to(&answer, from).await.unwrap();
        }
    });
    (address, asks)
}

async fn client(server: std::net::SocketAddr) -> UdpSocket {
    let udp = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    udp.connect(server).await.unwrap();
    udp
}

#[tokio::test]
async fn address_discovery_asks_again_until_answered() {
    let wait = Duration::from_millis(100);
    for lost in [0, 1, DISCOVERY_ASKS - 1] {
        let (server, asks) = voice_server(lost).await;
        let found = discover_waiting(&client(server).await, 7, [wait; DISCOVERY_ASKS]).await;
        assert_eq!(
            found.unwrap(),
            ("203.0.113.5".parse().unwrap(), 50_000),
            "{lost} lost"
        );
        assert_eq!(*lock(&asks), lost + 1);
    }
}

/// Off, the default, the first packet on the socket is discovery's 74
/// bytes, as before; on, Drover's two come first, then the pause.
/// One test, as the setting is the process's.
#[tokio::test]
async fn priming_follows_the_setting() {
    for on in [false, true] {
        icebreak_discord_proto::net::set_prime(on.then(icebreak_discord_proto::net::Prime::drover));
        let server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let udp = client(server.local_addr().unwrap()).await;
        let started = std::time::Instant::now();
        primed(&udp).await;
        udp.send(&[0u8; 74]).await.unwrap();
        let mut lengths = Vec::new();
        let mut packet = [0u8; 1500];
        loop {
            let (length, _) = server.recv_from(&mut packet).await.unwrap();
            lengths.push(length);
            if length == 74 {
                break;
            }
        }
        if on {
            assert_eq!(lengths, [1, 1, 74]);
            assert!(started.elapsed() >= icebreak_discord_proto::net::DROVER_DELAY);
        } else {
            assert_eq!(lengths, [74]);
        }
    }
    icebreak_discord_proto::net::set_prime(None);
}

#[test]
fn address_discovery_retries_early_with_the_same_total_budget() {
    assert_eq!(DISCOVERY_WAITS[0], Duration::from_millis(250));
    assert_eq!(
        DISCOVERY_WAITS.iter().sum::<Duration>(),
        Duration::from_secs(5)
    );
}

#[tokio::test]
async fn address_discovery_gives_up_on_a_silent_server() {
    let wait = Duration::from_millis(100);
    let (server, asks) = voice_server(usize::MAX).await;
    let started = std::time::Instant::now();
    let error = discover_waiting(&client(server).await, 7, [wait; DISCOVERY_ASKS])
        .await
        .unwrap_err();
    let took = started.elapsed();
    assert_eq!(
        error.to_string(),
        "the voice server didn't answer address discovery, asked 5 times over 0.5 s"
    );
    assert!(
        took >= wait * DISCOVERY_ASKS as u32 && took < wait * (DISCOVERY_ASKS as u32 + 3),
        "{took:?}"
    );
    assert_eq!(*lock(&asks), DISCOVERY_ASKS);
}

#[test]
fn reads_an_address_discovery_answer() {
    let mut answer = [0u8; 74];
    answer[..2].copy_from_slice(&[0, 2]);
    answer[8..11].copy_from_slice(b"::1");
    answer[72..].copy_from_slice(&[1, 2]);
    assert_eq!(discovered(&answer).unwrap(), ("::1".parse().unwrap(), 258));
    assert!(discovered(&answer[..73]).is_err());
    answer[8] = b'x';
    assert!(discovered(&answer).is_err());
    answer[8] = b':';
    answer[1] = 1;
    assert!(discovered(&answer).is_err());
}
