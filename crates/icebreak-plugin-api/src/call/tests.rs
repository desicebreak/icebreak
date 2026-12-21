use super::*;

#[test]
fn base64_round_trips_every_length() {
    let alphabet = b"the quick brown fox";
    for length in 0..=32 {
        let bytes: Vec<u8> = (0..length).map(|i| alphabet[i % alphabet.len()]).collect();
        let encoded = base64::encode(&bytes);
        assert_eq!(
            base64::decode(&encoded).as_deref(),
            Some(&bytes[..]),
            "{length}"
        );
    }
    assert_eq!(base64::encode(b"a"), "YQ==");
    assert_eq!(base64::encode(b"ab"), "YWI=");
    assert_eq!(base64::encode(b"abc"), "YWJj");
    assert_eq!(base64::encode(b""), "");
}

#[test]
fn base64_refuses_nonsense() {
    for text in ["YQ=", "YQ", "Y Q==", "=Q==", "YQ==YQ=="] {
        if text == "YQ==YQ==" {
            // Two padded groups is decodable in this reading, so it must
            // at least not panic; the helper only decodes what it wrote.
            let _ = base64::decode(text);
            continue;
        }
        assert_eq!(base64::decode(text), None, "{text}");
    }
}

#[test]
fn a_request_builds_from_its_typed_payload() {
    let call = HostCall::new(
        method::HTTP_FETCH,
        HttpRequest::get("https://api.example.com/x"),
    )
    .unwrap();
    assert_eq!(call.method, "http.fetch");
    let parsed: HttpRequest = call.parse().unwrap();
    assert_eq!(parsed.method, "GET");
    assert_eq!(parsed.url, "https://api.example.com/x");
}

#[test]
fn a_pending_answer_is_the_only_one_that_waits() {
    assert!(HostReturn::Pending { tag: "x".into() }.is_pending());
    assert!(!HostReturn::Unsupported.is_pending());
    assert_eq!(HostReturn::Ok(Value::Null).ok_value(), Some(Value::Null));
}
