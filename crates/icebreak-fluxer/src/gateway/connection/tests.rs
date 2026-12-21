use super::*;
use crate::gateway::codec::{Passthrough, Plain};
use crate::gateway::socket::Canned;
use serde_json::json;

fn identify() -> Identify {
    Identify {
        token: String::new(),
        capabilities: 0,
        properties: Default::default(),
        compress: false,
    }
}

fn connection() -> Connection {
    Connection::new(
        Secret::new("token"),
        identify(),
        Box::new(Plain::new()),
        Box::new(Passthrough),
        Bounds::default(),
    )
}

fn frame(value: serde_json::Value) -> Option<Vec<u8>> {
    Some(serde_json::to_vec(&value).expect("JSON"))
}

#[test]
fn hello_starts_the_session_and_identifies() {
    let mut socket = Canned::new([frame(json!({"op": 10, "d": {"heartbeat_interval": 1000}}))]);
    let mut connection = connection();
    let now = Instant::now();
    let step = connection.receive(&mut socket, now).expect("a step");
    assert!(matches!(step, Step::Send(Command::Identify(_))), "{step:?}");
    assert_eq!(connection.state(), State::Alive);
    assert_eq!(socket.sent().len(), 1);
    // And the identify carried the account's token, not an empty one.
    let sent = String::from_utf8(socket.sent()[0].clone()).expect("text");
    assert!(sent.contains("\"token\":\"token\""), "{sent}");
}

#[test]
fn a_ready_comes_up_and_a_heartbeat_ack_clears_the_beat() {
    let mut socket = Canned::new([
        frame(json!({"op": 10, "d": {"heartbeat_interval": 1000}})),
        frame(
            json!({"op": 0, "s": 1, "t": "READY", "d": {"session_id": "s", "user": {"id": "10", "username": "ann"}}}),
        ),
        frame(json!({"op": 11})),
    ]);
    let mut connection = connection();
    let now = Instant::now();
    connection.receive(&mut socket, now).expect("hello");
    let step = connection.receive(&mut socket, now).expect("ready");
    assert!(
        matches!(
            step,
            Step::Event {
                sequence: Some(1),
                ..
            }
        ),
        "{step:?}"
    );
    assert_eq!(connection.state(), State::Ready);
    assert!(connection.started());

    let step = connection.receive(&mut socket, now).expect("ack");
    assert_eq!(step, Step::Waiting);
    assert!(!connection.has_missed_heartbeat());
}

#[test]
fn a_lost_line_is_reopened_and_its_hello_taken() {
    let mut socket = Canned::new([frame(json!({"op": 10, "d": {"heartbeat_interval": 1000}}))]);
    let mut connection = connection();
    let now = Instant::now();
    connection.receive(&mut socket, now).expect("hello");
    assert_eq!(connection.state(), State::Alive);

    // The line goes without the protocol saying so, which is what a closed
    // socket or a failed read is: the session has to hear about it, or the
    // next socket's Hello is refused as one nobody opened.
    let transition = connection.lost();
    assert!(
        matches!(transition, Transition::Reconnect { .. }),
        "{transition:?}"
    );
    assert_eq!(connection.state(), State::Reconnecting);

    // And with the next socket, its Hello is the one being opened.
    connection.reopen(Box::new(Plain::new()), Box::new(Passthrough));
    let mut second = Canned::new([frame(json!({"op": 10, "d": {"heartbeat_interval": 1000}}))]);
    let step = connection
        .receive(&mut second, now)
        .expect("a Hello the session is opening for");
    assert!(
        matches!(
            step,
            Step::Send(Command::Resume { .. } | Command::Identify(_))
        ),
        "{step:?}"
    );
}

#[test]
fn a_known_event_is_handed_over_with_its_sequence() {
    let mut socket = Canned::new([
        frame(json!({"op": 10, "d": {"heartbeat_interval": 1000}})),
        frame(json!({"op": 0, "s": 4, "t": "MESSAGE_CREATE", "d": {"id": "1", "channel_id": "2"}})),
    ]);
    let mut connection = connection();
    let now = Instant::now();
    connection.receive(&mut socket, now).expect("hello");
    let step = connection.receive(&mut socket, now).expect("a message");
    match step {
        Step::Event {
            sequence: Some(4),
            event,
        } => assert_eq!(event.name(), "MESSAGE_CREATE"),
        other => panic!("{other:?}"),
    }
    // Nothing is acknowledged until the tracker says it applied it.
    assert_eq!(connection.sequence(), None);
    connection.applied(4);
    assert_eq!(connection.sequence(), Some(4));
}

#[test]
fn an_unknown_opcode_and_an_unknown_event_are_both_survived() {
    let mut socket = Canned::new([
        frame(json!({"op": 10, "d": {"heartbeat_interval": 1000}})),
        frame(json!({"op": 200, "d": {"whatever": true}})),
        frame(json!({"op": 0, "s": 2, "t": "FUTURE_THING", "d": {"id": "1"}})),
    ]);
    let mut connection = connection();
    let now = Instant::now();
    connection.receive(&mut socket, now).expect("hello");
    assert_eq!(
        connection.receive(&mut socket, now).expect("unknown op"),
        Step::Waiting
    );
    match connection.receive(&mut socket, now).expect("unknown event") {
        Step::Event { event, .. } => assert_eq!(event.name(), "FUTURE_THING"),
        other => panic!("{other:?}"),
    }
    assert_eq!(connection.state(), State::Alive);
}

#[test]
fn a_heartbeat_is_sent_when_it_is_due_and_names_the_applied_sequence() {
    let mut socket = Canned::new([frame(json!({"op": 10, "d": {"heartbeat_interval": 1000}}))]);
    let mut connection = connection();
    let now = Instant::now();
    connection.receive(&mut socket, now).expect("hello");
    connection.applied(7);
    assert_eq!(
        connection.heartbeat(&mut socket, now).expect("nothing due"),
        None
    );
    let sent = connection
        .heartbeat(&mut socket, now + Duration::from_secs(2))
        .expect("a heartbeat");
    assert_eq!(sent, Some(Command::Heartbeat { sequence: Some(7) }));
    assert!(connection.has_missed_heartbeat());
    assert_eq!(socket.sent().len(), 2);
}

#[test]
fn opcode_7_reconnects_and_an_invalid_session_may_or_may_not_resume() {
    let mut socket = Canned::new([
        frame(json!({"op": 10, "d": {"heartbeat_interval": 1000}})),
        frame(json!({"op": 7})),
        frame(json!({"op": 9, "d": false})),
        frame(json!({"op": 9, "d": true})),
    ]);
    let mut connection = connection();
    let now = Instant::now();
    connection.receive(&mut socket, now).expect("hello");
    assert!(matches!(
        connection.receive(&mut socket, now).expect("reconnect"),
        Step::Ended(Transition::Reconnect { .. })
    ));
    assert!(matches!(
        connection
            .receive(&mut socket, now)
            .expect("invalid, not resumable"),
        Step::Ended(Transition::Identify)
    ));
    assert!(matches!(
        connection
            .receive(&mut socket, now)
            .expect("invalid, resumable"),
        Step::Ended(Transition::Resume)
    ));
}

#[test]
fn a_refused_token_stops_the_session_and_says_so() {
    let mut socket = Canned::new([
        frame(json!({"op": 10, "d": {"heartbeat_interval": 1000}})),
        frame(json!({"op": 12, "d": {"code": "AUTHENTICATION_FAILED"}})),
    ]);
    let mut connection = connection();
    let now = Instant::now();
    connection.receive(&mut socket, now).expect("hello");
    match connection.receive(&mut socket, now).expect("refused") {
        Step::Ended(Transition::Stop(reason)) => assert!(reason.contains("AUTHENTICATION")),
        other => panic!("{other:?}"),
    }
    assert_eq!(connection.state(), State::Ended);
}

#[test]
fn a_closed_socket_is_a_lost_line_which_resumes() {
    let mut socket = Canned::new([
        frame(json!({"op": 10, "d": {"heartbeat_interval": 1000}})),
        None,
    ]);
    let mut connection = connection();
    let now = Instant::now();
    connection.receive(&mut socket, now).expect("hello");
    assert!(matches!(
        connection.receive(&mut socket, now).expect("closed"),
        Step::Ended(Transition::Reconnect { .. })
    ));
    assert_eq!(connection.state(), State::Reconnecting);
}

#[test]
fn hello_without_an_interval_is_a_bounded_error() {
    let mut socket = Canned::new([frame(json!({"op": 10, "d": {}}))]);
    let mut connection = connection();
    assert!(connection.receive(&mut socket, Instant::now()).is_err());
}

#[test]
fn the_jitter_spreads_accounts_and_stays_in_range() {
    for interval in [1_000u64, 41_250, 60_000] {
        let value = jitter(interval);
        assert!((0.0..1.0).contains(&value), "{value}");
    }
}
