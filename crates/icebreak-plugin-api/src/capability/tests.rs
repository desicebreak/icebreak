use super::*;

#[test]
fn names_round_trip_through_json() {
    for capability in Capability::ALL {
        let json = serde_json::to_string(&capability).unwrap();
        assert_eq!(json, format!("\"{}\"", capability.as_str()));
        assert_eq!(
            serde_json::from_str::<Capability>(&json).unwrap(),
            capability
        );
    }
}

#[test]
fn hearing_every_key_is_its_own_capability_in_the_danger_tone() {
    let read: Capability = serde_json::from_str("\"keys.read\"").expect("a capability");
    assert_eq!(read, Capability::KeysRead);
    assert!(Capability::ALL.contains(&read));
    assert!(read.is_dangerous(), "the consent line is red");
    assert!(
        !read.is_powerful(),
        "no switch in Advanced, only the warning"
    );
    assert_eq!(
        read.summary(),
        "Sees which keys you press anywhere in Icebreak (not what you type into other apps)"
    );
}

#[test]
fn a_capability_nothing_checks_is_left_out_of_what_is_read() {
    let permissions: Permissions = serde_json::from_str(
        r#"{ "capabilities": ["messages.read", "files.save", "microphone", "typing.intercept"] }"#,
    )
    .expect("a manifest's permissions");
    assert_eq!(
        permissions.capabilities,
        [
            Capability::MessagesRead,
            Capability::FilesSave,
            Capability::Microphone,
            Capability::TypingIntercept
        ],
        "the microphone records now"
    );
    assert!(
        Capability::Microphone.is_implemented() && Capability::Microphone.asks_first(),
        "a recording is asked about the first time"
    );
    assert!(
        Capability::NetSocket.is_implemented(),
        "raw connections are built now"
    );
    assert!(
        Capability::TypingIntercept.is_implemented()
            && Capability::UploadsIntercept.is_implemented()
            && Capability::FilesSave.is_implemented()
            && Capability::VoiceRead.is_implemented(),
        "the typing and upload hooks, the save dialog and the voice reads are"
    );
}

#[test]
fn hosts_match_one_level_below_a_wildcard() {
    let pattern = HostPattern::parse("*.cdn.example.com").unwrap();
    assert!(pattern.matches("cdn.example.com"));
    assert!(pattern.matches("a.cdn.example.com"));
    assert!(!pattern.matches("example.com"));
    assert!(!pattern.matches("evilcdn.example.com"));
    assert!(!pattern.matches("cdn.example.com.evil.test"));

    let exact = HostPattern::parse("api.example.com").unwrap();
    assert!(exact.matches("API.example.com"));
    assert!(!exact.matches("x.api.example.com"));
}

#[test]
fn a_bare_wildcard_is_refused() {
    assert_eq!(
        HostPattern::parse("*").unwrap_err(),
        HostPatternError::BadWildcard
    );
    assert_eq!(
        HostPattern::parse("*.com").unwrap_err(),
        HostPatternError::BadHost
    );
}

#[test]
fn reading_messages_and_reaching_out_is_called_out() {
    let permissions = Permissions {
        capabilities: vec![Capability::MessagesRead, Capability::Network],
        network: vec![HostPattern::parse("api.example.com").unwrap()],
        ..Permissions::default()
    };
    let sentence = permissions.risky_combination().unwrap();
    assert!(sentence.contains("api.example.com"));
    assert!(sentence.contains("read your messages"));
}

#[test]
fn a_single_read_or_reach_is_not() {
    let quiet = Permissions {
        capabilities: vec![Capability::MessagesRead],
        ..Permissions::default()
    };
    assert!(quiet.risky_combination().is_none());
}
