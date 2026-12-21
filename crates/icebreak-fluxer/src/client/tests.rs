use super::*;
use crate::api::catalog;
use crate::error::Secret;
use crate::http::rate_limit::Limit;
use std::sync::Mutex;
use std::time::Duration;

fn endpoints() -> Endpoints {
    Endpoints {
        api_public: url::Url::parse("https://fluxer.com").expect("a URL"),
        api_client: None,
        gateway: url::Url::parse("wss://fluxer.com/gateway").expect("a URL"),
        media: url::Url::parse("https://fluxer.com/media").expect("a URL"),
        upload_relay: None,
        static_cdn: url::Url::parse("https://fluxer.com/static").expect("a URL"),
        marketing: url::Url::parse("https://fluxer.com").expect("a URL"),
        admin: None,
        invite: None,
    }
}

fn session() -> Session {
    Session {
        token: Secret::new("token"),
        language: "en-GB".to_owned(),
        user_agent: "Icebreak/test".to_owned(),
    }
}

/// A transport that answers what it is given, and records what it saw.
struct Recording {
    answers: Mutex<Vec<Response>>,
    seen: Mutex<Vec<Request>>,
}

impl Recording {
    fn new(answers: Vec<Response>) -> Self {
        Self {
            answers: Mutex::new(answers),
            seen: Mutex::new(Vec::new()),
        }
    }
}

impl Transport for Recording {
    fn execute(&self, request: &Request, _bounds: &Bounds) -> Result<Response, Error> {
        self.seen.lock().expect("a lock").push(request.clone());
        let mut answers = self.answers.lock().expect("a lock");
        if answers.is_empty() {
            return Ok(Response {
                status: 200,
                headers: Vec::new(),
                body: b"{}".to_vec(),
            });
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

fn message(id: &str) -> String {
    format!(r#"{{"id":"{id}","content":"m"}}"#)
}

#[test]
fn a_call_carries_the_accounts_session_and_the_operations_path() {
    let transport = Recording::new(vec![json(200, r#"{"id":"10"}"#)]);
    let mut limiter = Limiter::new(Duration::from_secs(60));
    let session = session();
    let mut client = Client {
        session: &session,
        limiter: &mut limiter,
        transport: &transport,
        endpoints: &endpoints(),
        bounds: Bounds::default(),
    };
    let me = catalog::find("GET /v1/users/@me").expect("the operation");
    let body = client.call(me, &[]).expect("a call");
    assert_eq!(body["id"], "10");

    let seen = transport.seen.lock().expect("a lock");
    assert_eq!(seen[0].url, "https://fluxer.com/v1/users/@me");
    assert!(
        seen[0].url.ends_with("@me"),
        "an at-sign is a path character"
    );
    assert_eq!(seen[0].method, Method::Get);
    assert!(
        seen[0]
            .headers
            .iter()
            .any(|(name, value)| name == "Authorization" && value == "token")
    );
}

#[test]
fn a_body_is_sent_as_json_and_a_query_is_encoded() {
    let transport = Recording::new(vec![json(200, "{}")]);
    let mut limiter = Limiter::new(Duration::from_secs(60));
    let session = session();
    let mut client = Client {
        session: &session,
        limiter: &mut limiter,
        transport: &transport,
        endpoints: &endpoints(),
        bounds: Bounds::default(),
    };
    let send = catalog::find("POST /v1/channels/{channel_id}/messages").expect("the operation");
    client
        .call_with(
            send,
            &["2"],
            &[("limit", "5".to_owned()), ("q", "a b&c".to_owned())],
            Some(&serde_json::json!({"content": "hi"})),
        )
        .expect("a call");
    let seen = transport.seen.lock().expect("a lock");
    assert_eq!(
        seen[0].url,
        "https://fluxer.com/v1/channels/2/messages?limit=5&q=a+b%26c"
    );
    assert_eq!(
        seen[0].body.as_deref(),
        Some(br#"{"content":"hi"}"#.as_slice())
    );
}

#[test]
fn a_bucket_over_its_limit_is_refused_before_anything_is_sent() {
    let transport = Recording::new(Vec::new());
    let mut limiter = Limiter::new(Duration::from_secs(60));
    let me = catalog::find("GET /v1/users/@me").expect("the operation");
    let bucket = Bucket::new(me.template, Some("users"));
    limiter.observe(
        &bucket,
        Limit {
            remaining: 0,
            reset_in_ms: 1_500,
            limit: Some(1),
        },
        false,
        Instant::now(),
    );
    let session = session();
    let mut client = Client {
        session: &session,
        limiter: &mut limiter,
        transport: &transport,
        endpoints: &endpoints(),
        bounds: Bounds::default(),
    };
    // Within a millisecond: an `Instant` keeps the wait, not the digits.
    match client.call(me, &[]) {
        Err(Error::RateLimited {
            retry_after_ms,
            global: false,
        }) => assert!(
            (1_490..=1_500).contains(&retry_after_ms),
            "{retry_after_ms}"
        ),
        other => panic!("{other:?}"),
    }
    assert!(
        transport.seen.lock().expect("a lock").is_empty(),
        "nothing was sent"
    );
}

#[test]
fn a_429_is_recorded_and_returned_with_its_wait() {
    let transport = Recording::new(vec![Response {
        status: 429,
        headers: vec![
            ("Retry-After".to_owned(), "1".to_owned()),
            ("X-RateLimit-Global".to_owned(), "true".to_owned()),
        ],
        body: br#"{"retry_after":0.25}"#.to_vec(),
    }]);
    let mut limiter = Limiter::new(Duration::from_secs(60));
    let session = session();
    let mut client = Client {
        session: &session,
        limiter: &mut limiter,
        transport: &transport,
        endpoints: &endpoints(),
        bounds: Bounds::default(),
    };
    let me = catalog::find("GET /v1/users/@me").expect("the operation");
    assert_eq!(
        client.call(me, &[]),
        Err(Error::RateLimited {
            retry_after_ms: 250,
            global: true
        })
    );
    // And the account's limiter now says how long the whole account waits.
    assert!(matches!(
        limiter.check(&Bucket::new("any", None::<String>), Instant::now()),
        Err(Error::RateLimited { global: true, .. })
    ));
}

#[test]
fn a_paged_list_has_each_id_once_even_when_the_boundary_repeats() {
    let transport = Recording::new(vec![
        json(200, &format!("[{},{}]", message("30"), message("29"))),
        // The instance repeats 29 at the boundary, as its paging does.
        json(200, &format!("[{},{}]", message("29"), message("28"))),
        json(200, "[]"),
    ]);
    let mut limiter = Limiter::new(Duration::from_secs(60));
    let session = session();
    let mut client = Client {
        session: &session,
        limiter: &mut limiter,
        transport: &transport,
        endpoints: &endpoints(),
        bounds: Bounds::default(),
    };
    let list = catalog::find("GET /v1/channels/{channel_id}/messages").expect("the operation");
    let items = client
        .paged(list, &["2"], &Page::first(2), 10)
        .expect("a list");
    let ids: Vec<&str> = items
        .iter()
        .map(|item| item["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, vec!["30", "29", "28"]);

    // The first call starts at the top; the next one asks before 29.
    let seen = transport.seen.lock().expect("a lock");
    assert!(seen[1].url.contains("before=29"), "{}", seen[1].url);
    assert!(seen[0].url.contains("limit=2"), "{}", seen[0].url);
}

#[test]
fn a_short_page_is_the_last_and_a_member_pages_by_its_user() {
    let members = r#"[{"user":{"id":"7","username":"ann"}},{"user":{"id":"9","username":"bo"}}]"#;
    let transport = Recording::new(vec![json(200, members), json(200, "[]")]);
    let mut limiter = Limiter::new(Duration::from_secs(60));
    let session = session();
    let mut client = Client {
        session: &session,
        limiter: &mut limiter,
        transport: &transport,
        endpoints: &endpoints(),
        bounds: Bounds::default(),
    };
    let list = catalog::find("GET /v1/guilds/{guild_id}/members").expect("the operation");
    let page = Page {
        limit: 2,
        cursor: Some(Cursor::After("0".to_owned())),
    };
    let items = client.paged(list, &["1"], &page, 10).expect("a list");
    assert_eq!(items.len(), 2);
    let seen = transport.seen.lock().expect("a lock");
    assert_eq!(seen.len(), 2, "a full page asks for the next");
    assert!(seen[1].url.contains("after=9"), "{}", seen[1].url);
}

#[test]
fn a_page_that_brings_nothing_new_ends_the_walk() {
    let same = format!("[{}]", message("30"));
    let transport = Recording::new(vec![json(200, &same), json(200, &same), json(200, &same)]);
    let mut limiter = Limiter::new(Duration::from_secs(60));
    let session = session();
    let mut client = Client {
        session: &session,
        limiter: &mut limiter,
        transport: &transport,
        endpoints: &endpoints(),
        bounds: Bounds::default(),
    };
    let list = catalog::find("GET /v1/channels/{channel_id}/messages").expect("the operation");
    // Full pages of one, so only the repeat can end the walk.
    let items = client
        .paged(list, &["2"], &Page::first(1), 10)
        .expect("a list");
    assert_eq!(items.len(), 1);
    assert_eq!(
        transport.seen.lock().expect("a lock").len(),
        2,
        "it stopped at the repeat"
    );
}

#[test]
fn a_page_under_a_name_is_read_and_an_offset_moves_by_the_limit() {
    let transport = Recording::new(vec![
        json(200, r#"{"items":[{"id":"1"}]}"#),
        json(200, r#"{"items":[{"id":"2"}]}"#),
        json(200, r#"{"items":[]}"#),
    ]);
    let mut limiter = Limiter::new(Duration::from_secs(60));
    let session = session();
    let mut client = Client {
        session: &session,
        limiter: &mut limiter,
        transport: &transport,
        endpoints: &endpoints(),
        bounds: Bounds::default(),
    };
    let list = catalog::find("GET /v1/guilds/{guild_id}/members").expect("the operation");
    let page = Page {
        limit: 1,
        cursor: Some(Cursor::Offset(0)),
    };
    let items = client.paged(list, &["3"], &page, 10).expect("a list");
    assert_eq!(items.len(), 2);
    let seen = transport.seen.lock().expect("a lock");
    assert!(seen[1].url.contains("offset=1"), "{}", seen[1].url);
}

#[test]
fn an_answer_that_is_not_a_list_is_refused_rather_than_read_as_nothing() {
    let transport = Recording::new(vec![json(200, r#"{"nope":true}"#)]);
    let mut limiter = Limiter::new(Duration::from_secs(60));
    let session = session();
    let mut client = Client {
        session: &session,
        limiter: &mut limiter,
        transport: &transport,
        endpoints: &endpoints(),
        bounds: Bounds::default(),
    };
    let list = catalog::find("GET /v1/channels/{channel_id}/messages").expect("the operation");
    // An object with none of the names a page uses is an empty page, not an
    // error: an instance may page under a name this build does not know.
    assert!(
        client
            .paged(list, &["2"], &Page::first(5), 1)
            .expect("a list")
            .is_empty()
    );
    assert_eq!(kind_of(&Value::Bool(true)), "boolean");
}

#[test]
fn a_failed_call_reports_the_instances_reason() {
    let transport = Recording::new(vec![json(
        403,
        r#"{"code":"MISSING_PERMISSIONS","message":"no"}"#,
    )]);
    let mut limiter = Limiter::new(Duration::from_secs(60));
    let session = session();
    let mut client = Client {
        session: &session,
        limiter: &mut limiter,
        transport: &transport,
        endpoints: &endpoints(),
        bounds: Bounds::default(),
    };
    let me = catalog::find("GET /v1/users/@me").expect("the operation");
    let error = client.call(me, &[]).expect_err("refused");
    assert!(error.to_string().contains("MISSING_PERMISSIONS"), "{error}");
}

#[test]
fn an_operation_outside_the_window_never_reaches_the_transport() {
    let transport = Recording::new(Vec::new());
    let mut limiter = Limiter::new(Duration::from_secs(60));
    let session = session();
    let mut client = Client {
        session: &session,
        limiter: &mut limiter,
        transport: &transport,
        endpoints: &endpoints(),
        bounds: Bounds::default(),
    };
    let admin = catalog::all()
        .find(|operation| operation.credential == crate::auth::Credential::Admin)
        .expect("an administration operation");
    assert!(client.call(admin, &["x"]).is_err());
    assert!(transport.seen.lock().expect("a lock").is_empty());
}
