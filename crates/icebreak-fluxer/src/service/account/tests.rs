use super::*;
use crate::http::{Request, Response};
use crate::id::{FluxerAccountId, FluxerInstanceKey};
use crate::instance::{AddressPolicy, Origin, RawEndpoints};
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
        features: crate::instance::Features::default(),
        limits: crate::instance::Limits::default(),
    }
}

fn account() -> Account {
    Account::new(Parts {
        key: FluxerAccountKey::new(
            FluxerAccountId::new(),
            FluxerInstanceKey::official(),
            crate::id::FluxerUserId::parse("10").expect("a user"),
        ),
        discovered: discovered(),
        session: Session {
            token: crate::error::Secret::new("token"),
            language: "en".to_owned(),
            user_agent: "Icebreak/test".to_owned(),
        },
        retry_cap: std::time::Duration::from_secs(60),
        max_messages: 4,
        max_open_rooms: 2,
        max_active_guilds: 2,
        bounds: Bounds::default(),
    })
}

/// A transport that answers in order and records what it saw.
struct Answers {
    answers: Mutex<Vec<Response>>,
    seen: Mutex<Vec<Request>>,
}

impl Answers {
    fn new(answers: Vec<Response>) -> Self {
        Self {
            answers: Mutex::new(answers),
            seen: Mutex::new(Vec::new()),
        }
    }
}

impl Transport for Answers {
    fn execute(&self, request: &Request, _bounds: &Bounds) -> Result<Response, Error> {
        self.seen.lock().expect("a lock").push(request.clone());
        let mut answers = self.answers.lock().expect("a lock");
        if answers.is_empty() {
            return Ok(json(200, "null"));
        }
        Ok(answers.remove(0))
    }
}

fn json(status: u16, body: &str) -> Response {
    Response {
        status,
        headers: vec![("Content-Type".to_owned(), "application/json".to_owned())],
        body: body.as_bytes().to_vec(),
    }
}

#[test]
fn two_accounts_are_two_sessions_and_two_sets_of_limits() {
    let first = account();
    let second = account();
    assert_ne!(first.key.account, second.key.account);
    assert_eq!(first.sequence(), None);
    assert!(first.snapshot().guilds().is_empty());
    assert!(second.snapshot().guilds().is_empty());
}

#[test]
fn a_guild_list_is_put_into_the_snapshot_so_polling_and_dispatches_agree() {
    let transport = Answers::new(vec![json(
        200,
        r#"[{"id":"1","name":"a server"},{"id":"2","name":"another"}]"#,
    )]);
    let mut account = account();
    let guilds = account.guilds(&transport).expect("guilds");
    assert_eq!(guilds.len(), 2);
    assert_eq!(account.snapshot().guilds().len(), 2);
    assert_eq!(
        account.snapshot().guild(&Id::new("2")).unwrap().name,
        "another"
    );
    assert_eq!(
        transport.seen.lock().unwrap()[0].url,
        "https://fluxer.com/v1/users/@me/guilds"
    );
}

#[test]
fn a_message_that_is_too_long_for_the_instance_is_refused_before_it_is_sent() {
    let transport = Answers::new(Vec::new());
    let mut account = account();
    let long = "a".repeat(usize::try_from(account.discovered.limits.message_length).unwrap() + 1);
    let error = account
        .send(&transport, &Id::new("2"), &long, None)
        .expect_err("too long");
    assert!(error.to_string().contains("up to"));
    assert!(
        account
            .send(&transport, &Id::new("2"), "   ", None)
            .is_err()
    );
    assert!(transport.seen.lock().unwrap().is_empty());
}

#[test]
fn sending_keeps_what_the_instance_stored_in_the_room() {
    let transport = Answers::new(vec![json(
        200,
        r#"{"id":"40","channel_id":"2","author":{"id":"10","username":"ann"},"content":"hi"}"#,
    )]);
    let mut account = account();
    let room = Id::new("2");
    account.open_room(room.clone());
    let message = account.send(&transport, &room, "hi", None).expect("sent");
    assert_eq!(message.id, Id::new("40"));
    assert_eq!(account.snapshot().messages(&room).len(), 1);
    let seen = transport.seen.lock().unwrap();
    assert_eq!(seen[0].method, crate::http::Method::Post);
    assert!(seen[0].url.ends_with("/v1/channels/2/messages"));
}

#[test]
fn history_opens_the_room_and_a_reply_names_the_message_it_answers() {
    let transport = Answers::new(vec![
        json(
            200,
            r#"[{"id":"40","channel_id":"2","author":{"id":"10","username":"a"},"content":"x"}]"#,
        ),
        json(
            200,
            r#"{"id":"41","channel_id":"2","author":{"id":"10","username":"a"},"content":"y"}"#,
        ),
    ]);
    let mut account = account();
    let room = Id::new("2");
    let messages = account
        .history(&transport, &room, &Page::first(2), 1)
        .expect("history");
    assert_eq!(messages.len(), 1);
    assert!(account.snapshot().is_open(&room));

    account
        .send(&transport, &room, "y", Some(&Id::new("40")))
        .expect("a reply");
    let seen = transport.seen.lock().unwrap();
    let body = String::from_utf8(seen[1].body.clone().expect("a body")).expect("text");
    assert!(body.contains(r#""message_id":"40""#), "{body}");
}

#[test]
fn a_reaction_is_added_and_taken_back_on_the_documented_route() {
    let transport = Answers::new(vec![json(204, ""), json(204, "")]);
    let mut account = account();
    let (room, item) = (Id::new("2"), Id::new("40"));
    account
        .react(&transport, &room, &item, "blob:77")
        .expect("added");
    account
        .unreact(&transport, &room, &item, "👍")
        .expect("taken back");
    let seen = transport.seen.lock().unwrap();
    assert_eq!(seen[0].method, crate::http::Method::Put);
    assert!(
        seen[0]
            .url
            .ends_with("/v1/channels/2/messages/40/reactions/blob:77/@me"),
        "{}",
        seen[0].url
    );
    assert_eq!(seen[1].method, crate::http::Method::Delete);
    assert!(
        seen[1]
            .url
            .ends_with("/v1/channels/2/messages/40/reactions/%F0%9F%91%8D/@me"),
        "{}",
        seen[1].url
    );
}

#[test]
fn every_operation_is_one_the_catalog_names_and_an_administration_one_is_refused() {
    let transport = Answers::new(Vec::new());
    let mut account = account();
    assert!(
        named("GET /v1/admin/guilds").is_ok(),
        "the catalog names it"
    );
    let admin = named("GET /v1/admin/guilds").expect("an operation");
    let error = account
        .client(&transport)
        .call(admin, &[])
        .expect_err("refused");
    assert!(
        error.to_string().contains("signs in as a person"),
        "{error}"
    );
    assert!(transport.seen.lock().unwrap().is_empty());
    // And a key the documentation does not have is refused by name.
    assert!(named("GET /v1/not/a/thing").is_err());
}

#[test]
fn a_dispatch_applied_leaves_the_sequence_a_resume_names() {
    let mut account = account();
    let ready = crate::gateway::Event::parse(
        "READY",
        json!({"session_id":"s","user":{"id":"10","username":"ann"}}),
    )
    .expect("ready");
    assert_eq!(account.apply(Some(1), &ready), crate::model::Applied::Now);
    assert_eq!(account.sequence(), Some(1));
    assert_eq!(account.snapshot().me.as_ref().unwrap().username, "ann");
    // One at the same sequence again changes nothing and keeps it.
    let resumed = crate::gateway::Event::parse("RESUMED", json!({})).expect("resumed");
    assert_eq!(
        account.apply(Some(1), &resumed),
        crate::model::Applied::AlreadyApplied
    );
    // A new READY is a new session, which counts from one again.
    assert_eq!(account.apply(Some(1), &ready), crate::model::Applied::Now);
    assert_eq!(account.sequence(), Some(1));
}
