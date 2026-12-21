use super::*;
use crate::instance::{AddressPolicy, Origin, RawEndpoints};

fn endpoints() -> Endpoints {
    let origin = Origin::parse("https://fluxer.com", AddressPolicy::default()).unwrap();
    RawEndpoints {
        api_public: Some("https://fluxer.com".to_owned()),
        gateway: Some("wss://fluxer.com/gateway".to_owned()),
        media: Some("https://fluxer.com/media".to_owned()),
        static_cdn: Some("https://fluxer.com/static".to_owned()),
        marketing: Some("https://fluxer.com".to_owned()),
        ..RawEndpoints::default()
    }
    .validate(&origin)
    .unwrap()
}

fn session() -> Session {
    Session {
        token: Secret::new("very-secret-token"),
        language: "en-GB".to_owned(),
        user_agent: "Icebreak/0.4.1 (fluxer)".to_owned(),
    }
}

#[test]
fn a_request_is_built_against_the_discovered_api() {
    let endpoints = endpoints();
    let request = RequestBuilder::new(&endpoints, Method::Get, &["channels", "10", "messages"])
        .query("limit", 50)
        .query("around", "123")
        .build()
        .unwrap();
    assert_eq!(request.method, Method::Get);
    assert_eq!(
        request.url,
        "https://fluxer.com/v1/channels/10/messages?limit=50&around=123"
    );
    assert!(request.body.is_none());
}

#[test]
fn a_message_body_carries_its_json() {
    let endpoints = endpoints();
    let request = RequestBuilder::new(&endpoints, Method::Post, &["channels", "10", "messages"])
        .json(&serde_json::json!({"content": "hi"}))
        .unwrap()
        .build()
        .unwrap();
    assert_eq!(
        request.body.as_deref(),
        Some(br#"{"content":"hi"}"#.as_slice())
    );
    assert!(
        request
            .headers
            .iter()
            .any(|(name, value)| name == "Content-Type" && value == "application/json")
    );
}

#[test]
fn a_path_segment_cannot_add_one_of_its_own() {
    assert_eq!(encode_segment("10"), "10");
    assert_eq!(encode_segment("a b"), "a%20b");
    assert_eq!(encode_segment("../../admin"), "..%2F..%2Fadmin");
    assert_eq!(encode_segment("a?b=c#d"), "a%3Fb=c%23d");
    // A colon is a path character, so a reaction's name keeps its shape.
    assert_eq!(encode_segment(":emoji:"), ":emoji:");
    assert_eq!(encode_segment("ü"), "%C3%BC");
    assert_eq!(encode_segment(""), "");

    let endpoints = endpoints();
    let request = RequestBuilder::new(&endpoints, Method::Get, &["users", "../admin"])
        .query("q", "a b&c=d")
        .build()
        .unwrap();
    assert_eq!(
        request.url,
        "https://fluxer.com/v1/users/..%2Fadmin?q=a+b%26c%3Dd"
    );
}

#[test]
fn a_request_prints_no_secret() {
    let request = Request {
        method: Method::Post,
        url: "https://x.test/media/a.png?signature=deadbeef&expires=1".to_owned(),
        headers: vec![
            ("Authorization".to_owned(), "very-secret-token".to_owned()),
            ("Cookie".to_owned(), "session=abc".to_owned()),
            ("X-Captcha-Token".to_owned(), "altcha".to_owned()),
            ("X-Fluxer-Sudo-Mode-JWT".to_owned(), "proof".to_owned()),
            ("Accept".to_owned(), "application/json".to_owned()),
        ],
        body: Some(br#"{"content":"hi"}"#.to_vec()),
    };
    let debug = format!("{request:?}");
    for secret in [
        "very-secret-token",
        "session=abc",
        "altcha",
        "proof",
        "deadbeef",
        "signature",
    ] {
        assert!(!debug.contains(secret), "{debug} still has {secret}");
    }
    assert!(debug.contains("application/json"), "{debug}");
    assert!(debug.contains("16 bytes"), "{debug}");
    assert!(
        debug.contains("https://x.test/media/a.png?<redacted>"),
        "{debug}"
    );
}

#[test]
fn a_url_is_redacted_where_a_capability_lives() {
    assert_eq!(redact_url("https://x.test/a"), "https://x.test/a");
    assert_eq!(
        redact_url("https://x.test/a?token=1"),
        "https://x.test/a?<redacted>"
    );
    assert_eq!(
        redact_url("https://x.test/a?token=1#frag"),
        "https://x.test/a?<redacted>#frag"
    );
    assert_eq!(
        redact_url("https://u:p@x.test/a"),
        "https://<redacted>@x.test/a"
    );
    assert_eq!(
        redact_url("https://x.test/a?b@c"),
        "https://x.test/a?<redacted>"
    );
    assert_eq!(redact_url("not a url"), "not a url");
    assert_eq!(redact_url(""), "");
}

#[test]
fn a_session_sends_its_token_and_one_language_line() {
    let headers = session().headers();
    assert!(headers.contains(&("Authorization".to_owned(), "very-secret-token".to_owned())));
    let languages: Vec<&str> = headers
        .iter()
        .filter(|(name, _)| name == "Accept-Language")
        .map(|(_, value)| value.as_str())
        .collect();
    assert_eq!(languages, vec!["en;q=0.9, en-GB"]);

    let no_language = Session {
        language: String::new(),
        ..session()
    };
    assert_eq!(
        no_language
            .headers()
            .iter()
            .filter(|(name, _)| name == "Accept-Language")
            .count(),
        1
    );
}

fn response(status: u16, body: &str, headers: &[(&str, &str)]) -> Response {
    Response {
        status,
        headers: headers
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect(),
        body: body.as_bytes().to_vec(),
    }
}

#[test]
fn a_status_becomes_the_error_it_stands_for() {
    assert_eq!(response(401, "", &[]).error(), Error::AuthExpired);
    assert_eq!(
        response(403, r#"{"code":"MISSING_PERMISSIONS","message":"no"}"#, &[]).error(),
        Error::Capability("MISSING_PERMISSIONS: no".to_owned())
    );
    assert_eq!(
        response(400, r#"{"code":"CAPTCHA_REQUIRED"}"#, &[]).error(),
        Error::status(400, "CAPTCHA_REQUIRED".to_owned())
    );
    assert_eq!(
        response(429, r#"{"retry_after":1.25}"#, &[]).error(),
        Error::RateLimited {
            retry_after_ms: 1_250,
            global: false
        }
    );
    assert_eq!(
        response(
            429,
            r#"{"retry_after":0.1}"#,
            &[("X-RateLimit-Global", "true")]
        )
        .error(),
        Error::RateLimited {
            retry_after_ms: 100,
            global: true
        }
    );
    assert!(matches!(
        response(503, "", &[]).error(),
        Error::Transport(_)
    ));
    assert_eq!(
        response(404, "", &[]).error(),
        Error::status(404, "no reason was given".to_owned())
    );
    assert!(!response(401, "", &[]).error().is_retryable());
    assert!(response(502, "", &[]).error().is_retryable());
}

#[test]
fn a_wait_prefers_the_body_over_the_rounded_header() {
    assert_eq!(
        response(429, r#"{"retry_after":0.5}"#, &[("Retry-After", "1")]).retry_after_ms(),
        500
    );
    assert_eq!(
        response(429, r#"{"retry_after_ms":250}"#, &[]).retry_after_ms(),
        250
    );
    assert_eq!(
        response(429, "", &[("Retry-After", "2")]).retry_after_ms(),
        2_000
    );
    assert_eq!(response(429, "", &[]).retry_after_ms(), 0);
    assert_eq!(
        response(429, "not json", &[("Retry-After", "spam")]).retry_after_ms(),
        0
    );
}

#[test]
fn a_bucket_is_read_from_the_headers() {
    let limit = response(
        200,
        "",
        &[
            ("X-RateLimit-Remaining", "4"),
            ("X-RateLimit-Reset-After", "1.5"),
            ("X-RateLimit-Limit", "5"),
        ],
    )
    .bucket()
    .expect("a bucket");
    assert_eq!(limit.remaining, 4);
    assert_eq!(limit.reset_in_ms, 1_500);
    assert_eq!(limit.limit, Some(5));
    assert_eq!(response(200, "", &[]).bucket(), None);
    assert_eq!(
        response(200, "", &[("X-RateLimit-Remaining", "spam")]).bucket(),
        None
    );
}

#[test]
fn an_answer_that_is_not_json_says_so_without_dumping_it() {
    let html = response(200, "<html>nope</html>", &[]);
    let error = html.json().expect_err("not JSON");
    assert!(error.to_string().contains("not JSON"));
    assert!(response(200, r#"{"ok":true}"#, &[]).json().is_ok());
    assert!(response(200, "", &[]).json().is_err());
}

#[test]
fn a_post_is_not_repeated_blindly() {
    assert!(!Method::Post.is_idempotent());
    for method in [Method::Get, Method::Put, Method::Patch, Method::Delete] {
        assert!(method.is_idempotent(), "{method:?}");
    }
    assert_eq!(Method::Delete.as_str(), "DELETE");
}
