//! What a response may be: its cap, partial files, headers and credentials.
use super::*;

#[test]
fn a_response_over_its_cap_is_stopped() {
    let recorder = Recorder::new(vec![Reply::ok(&[b"aaaa", b"bbbb", b"cccc"])]);
    let fixture = Fixture::build(
        policy(&[Capability::Network], &["api.example.com"], None),
        Table::fixed("api.example.com", &["93.184.216.34"]),
        recorder,
    );
    let error = fixture
        .fetch_capped("https://api.example.com/x", 10)
        .expect_err("12 bytes is over a 10 byte cap");
    assert!(refusal(&error).contains("10"), "{}", refusal(&error));

    // The sentinel: the same answer under a cap it fits is returned whole.
    let recorder = Recorder::new(vec![Reply::ok(&[b"aaaa", b"bbbb", b"cccc"])]);
    let fixture = Fixture::build(
        policy(&[Capability::Network], &["api.example.com"], None),
        Table::fixed("api.example.com", &["93.184.216.34"]),
        recorder,
    );
    let answer = fixture.done("https://api.example.com/x");
    assert_eq!(answer.response.bytes, 12);
    assert_eq!(
        answer.response.body_base64.as_deref(),
        Some("YWFhYWJiYmJjY2Nj")
    );
}

#[test]
fn the_manifest_s_cap_is_a_request_and_has_a_ceiling() {
    assert_eq!(read_cap(0), limits::MAX_HTTP_RESPONSE_BYTES);
    assert_eq!(read_cap(1024), 1024);
    assert_eq!(
        read_cap(limits::MAX_HTTP_RESPONSE_CONSENTED_BYTES + 1),
        limits::MAX_HTTP_RESPONSE_CONSENTED_BYTES
    );
    assert_eq!(
        read_cap(u64::MAX),
        limits::MAX_HTTP_RESPONSE_CONSENTED_BYTES
    );
}

#[test]
fn an_interrupted_response_removes_its_partial_file() {
    let mut reply = Reply::ok(&[&vec![0; MAX_INLINE_BODY_BYTES as usize + 1]]);
    reply.chunks.push(None);
    let fixture = Fixture::build(
        policy(&[Capability::Network], &["api.example.com"], None),
        Table::fixed("api.example.com", &["93.184.216.34"]),
        Recorder::new(vec![reply]),
    );
    assert!(fixture.fetch("https://api.example.com/big").is_err());
    assert_eq!(
        std::fs::read_dir(fixture._directory.path().join("scratch"))
            .unwrap()
            .count(),
        0
    );
}

#[test]
fn a_body_too_large_for_one_answer_is_streamed_rather_than_held() {
    let piece = vec![b'z'; 64 * 1024];
    let chunks: Vec<&[u8]> = (0..14).map(|_| piece.as_slice()).collect();
    let recorder = Recorder::new(vec![Reply::ok(&chunks)]);
    let fixture = Fixture::build(
        policy(&[Capability::Network], &["api.example.com"], None),
        Table::fixed("api.example.com", &["93.184.216.34"]),
        recorder,
    );
    let answer = fixture.done("https://api.example.com/big");
    let total = (64 * 1024 * 14) as u64;
    assert!(total > MAX_INLINE_BODY_BYTES);
    assert_eq!(answer.response.bytes, total);
    assert_eq!(
        answer.response.body_base64, None,
        "a body this size travels as a file, not inside the answer"
    );
    let path = answer.body.expect("the body was streamed to a file");
    let written = std::fs::metadata(&path).expect("the streamed file").len();
    assert_eq!(written, total);
}

#[test]
fn the_headers_a_plugin_writes_are_not_the_ones_that_go() {
    let fixture = Fixture::open(
        policy(&[Capability::Network], &["api.example.com"], None),
        Table::fixed("api.example.com", &["93.184.216.34"]),
    );
    let request = HttpRequest {
        method: "POST".to_owned(),
        url: "https://api.example.com/x".to_owned(),
        headers: vec![
            ("Cookie".to_owned(), "session=discord-token".to_owned()),
            ("User-Agent".to_owned(), "DiscordBot/1".to_owned()),
            ("Authorization".to_owned(), "Bearer plugin-own".to_owned()),
            ("Connection".to_owned(), "keep-alive".to_owned()),
        ],
        body_base64: Some("aGk=".to_owned()),
        tag: None,
        body_upload: None,
    };
    let outcome = runtime()
        .block_on(fixture.gate.fetch(&fixture.plugin, request, 0))
        .expect("the request is allowed");
    assert!(matches!(outcome, Outcome::Done(_)));
    let plans = fixture.recorder.plans();
    let sent = &plans[0];
    let header = |name: &str| {
        sent.headers
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    };
    assert_eq!(header("cookie"), None, "a plugin sends no cookies");
    assert_eq!(header("user-agent"), Some("Icebreak-Plugin/1"));
    assert_eq!(
        header("authorization"),
        Some("Bearer plugin-own"),
        "the only Authorization is the one the plugin wrote"
    );
    assert_eq!(header("connection"), Some("close"));
    assert_eq!(header("host"), Some("api.example.com"));
    assert_eq!(sent.body_len, 2);

    // A header value that carries a line break is refused, not sent: it would
    // be a second header smuggled into the request.
    let smuggled = HttpRequest {
        method: "GET".to_owned(),
        url: "https://api.example.com/x".to_owned(),
        headers: vec![("x-note".to_owned(), "a\r\ncookie: x".to_owned())],
        body_base64: None,
        tag: None,
        body_upload: None,
    };
    assert!(
        runtime()
            .block_on(fixture.gate.fetch(&fixture.plugin, smuggled, 0))
            .is_err()
    );
}

#[test]
fn a_credential_does_not_follow_a_redirect_to_another_host() {
    let recorder = Recorder::new(vec![
        Reply::redirect("https://cdn.example.com/real"),
        Reply::ok(&[b"there"]),
    ]);
    let fixture = Fixture::build(
        policy(
            &[Capability::Network],
            &["api.example.com", "cdn.example.com"],
            None,
        ),
        Table::of(&[
            ("api.example.com", &["93.184.216.34"]),
            ("cdn.example.com", &["93.184.216.35"]),
        ]),
        recorder,
    );
    let request = HttpRequest {
        method: "GET".to_owned(),
        url: "https://api.example.com/go".to_owned(),
        headers: vec![("Authorization".to_owned(), "Bearer plugin-own".to_owned())],
        body_base64: None,
        tag: None,
        body_upload: None,
    };
    let outcome = runtime()
        .block_on(fixture.gate.fetch(&fixture.plugin, request, 0))
        .expect("the redirect is allowed");
    assert!(matches!(outcome, Outcome::Done(_)));
    let plans = fixture.recorder.plans();
    let header = |plan: &'_ ConnectPlanRecord, name: &str| -> Option<String> {
        plan.headers
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.clone())
    };
    assert_eq!(
        header(&plans[0], "authorization").as_deref(),
        Some("Bearer plugin-own"),
        "the plugin's own credential goes where the plugin pointed it"
    );
    assert_eq!(
        header(&plans[1], "authorization").as_deref(),
        None,
        "and not on to another host the first one chose"
    );
}
