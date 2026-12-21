use super::*;
use crate::gateway::socket::Canned;
use crate::http::{Bounds as HttpBounds, Request, Response};
use crate::id::{FluxerAccountId, FluxerInstanceKey};
use crate::instance::{AddressPolicy, Discovered, Features, Limits, Origin, RawEndpoints};
use crate::model::Id;
use std::sync::Mutex;

fn discovered() -> Discovered {
    let origin = Origin::parse("https://fluxer.com", AddressPolicy::default()).expect("an origin");
    let endpoints = RawEndpoints {
        api_public: Some("https://fluxer.com".to_owned()),
        gateway: Some("wss://fluxer.com/gateway".to_owned()),
        media: Some("https://fluxer.com/media".to_owned()),
        static_cdn: Some("https://fluxer.com/static".to_owned()),
        marketing: Some("https://fluxer.com".to_owned()),
        ..RawEndpoints::default()
    }
    .validate(&origin)
    .expect("endpoints");
    Discovered {
        origin,
        version: 1,
        endpoints,
        features: Features::default(),
        limits: Limits::default(),
    }
}

fn worker() -> Worker {
    let account = Account::new(crate::service::Parts {
        key: crate::id::FluxerAccountKey::new(
            FluxerAccountId::new(),
            FluxerInstanceKey::official(),
            crate::id::FluxerUserId::parse("10").expect("a user"),
        ),
        discovered: discovered(),
        session: crate::http::Session {
            token: Secret::new("token"),
            language: "en".to_owned(),
            user_agent: "Icebreak/test".to_owned(),
        },
        retry_cap: std::time::Duration::from_secs(60),
        max_messages: 4,
        max_open_rooms: 2,
        max_active_guilds: 2,
        bounds: HttpBounds::default(),
    });
    Worker::new(
        account,
        Secret::new("token"),
        Identify {
            token: String::new(),
            capabilities: 0,
            properties: Default::default(),
            compress: false,
        },
        false,
        Bounds::default(),
    )
}

struct Answers(Mutex<Vec<Response>>);

impl Transport for Answers {
    fn execute(&self, _request: &Request, _bounds: &HttpBounds) -> Result<Response, Error> {
        let mut answers = self.0.lock().expect("a lock");
        if answers.is_empty() {
            return Ok(Response {
                status: 200,
                headers: Vec::new(),
                body: b"null".to_vec(),
            });
        }
        Ok(answers.remove(0))
    }
}

fn json(body: &str) -> Response {
    Response {
        status: 200,
        headers: vec![("Content-Type".to_owned(), "application/json".to_owned())],
        body: body.as_bytes().to_vec(),
    }
}

#[test]
fn a_whole_connection_is_walked_from_hello_to_a_message() {
    let mut worker = worker();
    let mut socket = Canned::new([
        Some(serde_json::to_vec(&serde_json::json!({"op": 10, "d": {"heartbeat_interval": 1000}})).unwrap()),
        Some(serde_json::to_vec(&serde_json::json!({"op": 0, "s": 1, "t": "READY", "d": {"session_id": "s", "user": {"id": "10", "username": "ann"}}})).unwrap()),
        Some(serde_json::to_vec(&serde_json::json!({"op": 0, "s": 2, "t": "MESSAGE_CREATE", "d": {"id": "40", "channel_id": "2", "author": {"id": "10", "username": "ann"}, "content": "hi"}})).unwrap()),
    ]);
    let now = Instant::now();
    // Hello sends the identify, and nothing else: the session is ready
    // when READY comes.
    assert_eq!(
        worker.receive(&mut socket, now).expect("hello"),
        Event::Nothing
    );
    assert_eq!(socket.sent().len(), 1);
    let sent = String::from_utf8(socket.sent()[0].clone()).expect("text");
    assert!(sent.contains("\"op\":2"), "{sent}");
    assert_eq!(
        worker.receive(&mut socket, now).expect("ready"),
        Event::Ready
    );
    assert_eq!(worker.sequence(), Some(1));
    match worker.receive(&mut socket, now).expect("a message") {
        Event::Message(message) => {
            assert_eq!(message.content, "hi");
            assert_eq!(message.id, Id::new("40"));
        }
        other => panic!("{other:?}"),
    }
    // Applied and acknowledged, so a resume names two.
    assert_eq!(worker.sequence(), Some(2));
    assert_eq!(
        worker.account().snapshot().messages(&Id::new("2")).len(),
        0,
        "the room was never opened, so nothing is kept"
    );
}

#[test]
fn a_frame_taken_from_the_actor_writes_the_identify_and_answers_a_heartbeat_asked_for() {
    let mut worker = worker();
    let mut socket = Canned::new([]);
    let now = Instant::now();
    let hello =
        serde_json::to_vec(&serde_json::json!({"op": 10, "d": {"heartbeat_interval": 1000}}))
            .unwrap();
    assert_eq!(
        worker.take(&hello, &mut socket, now).expect("hello"),
        Event::Nothing
    );
    let asked = serde_json::to_vec(&serde_json::json!({"op": 1, "d": null})).unwrap();
    assert_eq!(
        worker.take(&asked, &mut socket, now).expect("asked"),
        Event::Nothing
    );
    let sent: Vec<String> = socket
        .sent()
        .iter()
        .map(|frame| String::from_utf8(frame.clone()).expect("text"))
        .collect();
    assert_eq!(sent.len(), 2, "{sent:?}");
    assert!(sent[0].contains("\"op\":2"), "{sent:?}");
    assert!(sent[1].contains("\"op\":1"), "{sent:?}");
    let ready = serde_json::to_vec(&serde_json::json!({"op": 0, "s": 1, "t": "READY", "d": {"session_id": "s", "user": {"id": "10", "username": "ann"}}})).unwrap();
    assert_eq!(
        worker.take(&ready, &mut socket, now).expect("ready"),
        Event::Ready
    );
    // The instance timed the session out: the next socket identifies
    // afresh, with no sequence from the old one.
    assert_eq!(
        worker.closed(Some(4009)),
        crate::gateway::session::Transition::Identify
    );
    assert_eq!(worker.sequence(), None);
    assert!(matches!(
        worker.opening(),
        crate::gateway::Command::Identify(_)
    ));
    assert_eq!(
        worker.take(&hello, &mut socket, now).expect("hello again"),
        Event::Nothing
    );
    // A refused token stops the account.
    assert!(!worker.closed(Some(4004)).will_reconnect());
}

#[test]
fn a_command_is_carried_out_through_the_accounts_own_session() {
    let mut worker = worker();
    let transport = Answers(Mutex::new(vec![json(
        r#"{"id":"41","channel_id":"2","author":{"id":"10","username":"ann"},"content":"hi"}"#,
    )]));
    let mut socket = Canned::new(Vec::new());
    match worker.carry_out(
        &Command::Send {
            room: Id::new("2"),
            body: "hi".to_owned(),
            reply: None,
        },
        &transport,
        &mut socket,
    ) {
        Event::Sent(message) => assert_eq!(message.id, Id::new("41")),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_failed_command_is_reported_rather_than_lost() {
    let mut worker = worker();
    let transport = Answers(Mutex::new(vec![Response {
        status: 403,
        headers: Vec::new(),
        body: br#"{"code":"MISSING_PERMISSIONS","message":"no"}"#.to_vec(),
    }]));
    let mut socket = Canned::new(Vec::new());
    match worker.carry_out(
        &Command::Delete {
            room: Id::new("2"),
            item: Id::new("41"),
        },
        &transport,
        &mut socket,
    ) {
        Event::Failed(reason) => assert!(reason.contains("MISSING_PERMISSIONS"), "{reason}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn opening_a_room_keeps_its_messages_and_subscribes_to_it() {
    let mut worker = worker();
    let transport = Answers(Mutex::new(Vec::new()));
    let mut socket = Canned::new(Vec::new());
    assert_eq!(
        worker.carry_out(
            &Command::Open {
                room: Id::new("2"),
                guild: Some(Id::new("1")),
            },
            &transport,
            &mut socket,
        ),
        Event::Nothing
    );
    assert!(worker.account().snapshot().is_open(&Id::new("2")));
    // The lazy request went out, which is what a member list comes from.
    assert_eq!(socket.sent().len(), 1);
    let sent = String::from_utf8(socket.sent()[0].clone()).expect("text");
    assert!(sent.contains("\"op\":14"), "{sent}");
}
