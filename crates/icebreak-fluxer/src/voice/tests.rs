use super::*;
use serde_json::json;
use std::sync::Mutex;

#[test]
fn a_grant_reads_and_keeps_its_region() {
    let grant: Grant = serde_json::from_value(json!({
        "endpoint": "wss://livekit.fluxer.com",
        "token": "grant-token",
        "region": "eu-west",
    }))
    .unwrap();
    assert_eq!(grant.region.as_deref(), Some("eu-west"));
    assert!(check_grant(&grant, "fluxer.com").is_ok());
    // A subdomain of the discovered host is the instance's own.
    assert!(check_grant(&grant, "livekit.fluxer.com").is_ok());

    let plain: Grant =
        serde_json::from_value(json!({"endpoint": "wss://x", "token": "t"})).unwrap();
    assert_eq!(plain.region, None);
    assert!(serde_json::from_value::<Grant>(json!({"token": "t"})).is_err());
}

#[test]
fn a_grant_that_points_elsewhere_is_refused() {
    let elsewhere = Grant {
        endpoint: "wss://evil.example/live".to_owned(),
        token: "grant-token".to_owned(),
        region: None,
    };
    let error = check_grant(&elsewhere, "fluxer.com").expect_err("another host");
    assert!(error.to_string().contains("evil.example"));
    assert!(
        check_grant(
            &Grant {
                endpoint: "wss://fluxer.com.evil.example".to_owned(),
                ..elsewhere.clone()
            },
            "fluxer.com"
        )
        .is_err()
    );
    assert!(
        check_grant(
            &Grant {
                token: String::new(),
                ..elsewhere.clone()
            },
            "fluxer.com"
        )
        .is_err()
    );
    assert!(
        check_grant(
            &Grant {
                endpoint: String::new(),
                ..elsewhere
            },
            "fluxer.com"
        )
        .is_err()
    );
}

#[test]
fn a_call_the_instance_calls_e2ee_is_refused_rather_than_claimed() {
    let failure = failure_of("VOICE_E2EE_REQUIRED", "this call is encrypted");
    assert_eq!(failure, Failure::E2eeRequired);
    assert!(failure.to_string().contains("the server's"));
    let answered = Answered {
        grant: Grant {
            endpoint: "wss://livekit.fluxer.com".to_owned(),
            token: "grant-token-xyz".to_owned(),
            region: None,
        },
        e2e: false,
        peer_to_peer: false,
        transport_key: Some("key".to_owned()),
    };
    assert!(!answered.e2e);
    assert!(answered.describe().contains("its own region"));
    assert!(!answered.describe().contains("end-to-end"));
    assert!(
        Answered {
            e2e: true,
            ..answered.clone()
        }
        .describe()
        .contains("end-to-end")
    );
    // And the token, which the media stack takes, prints no capability.
    let token = answered.token();
    assert_eq!(token.jwt, "grant-token-xyz");
    assert!(!format!("{token:?}").contains("grant-token-xyz"));
    assert!(format!("{token:?}").contains("<redacted>"));
}

#[test]
fn a_session_opens_through_the_one_media_stack() {
    struct Stack {
        joined: Mutex<Vec<SfuToken>>,
    }
    struct JoinedCall;
    impl Session for JoinedCall {
        fn participants(&self) -> Vec<String> {
            vec!["10".to_owned(), "11".to_owned()]
        }
        fn speakers(&self) -> Vec<String> {
            vec!["10".to_owned()]
        }
        fn camera(&mut self, _on: bool) -> Result<(), Error> {
            Ok(())
        }
        fn screen_share(&mut self, _on: bool) -> Result<(), Error> {
            Ok(())
        }
        fn leave(&mut self) -> Result<(), Error> {
            Ok(())
        }
    }
    impl Media for Stack {
        fn join(&self, token: &SfuToken) -> Result<Box<dyn Session>, Error> {
            self.joined.lock().expect("a lock").push(token.clone());
            Ok(Box::new(JoinedCall))
        }
    }
    let stack = Stack {
        joined: Mutex::new(Vec::new()),
    };
    let answered = Answered {
        grant: Grant {
            endpoint: "wss://livekit.fluxer.com".to_owned(),
            token: "grant".to_owned(),
            region: Some("eu-west".to_owned()),
        },
        e2e: false,
        peer_to_peer: false,
        transport_key: None,
    };
    let mut voice = Voice::new();
    assert_eq!(voice.state(), &State::Idle);
    voice
        .join(answered.clone(), &stack, "fluxer.com")
        .expect("a call");
    assert_eq!(
        voice.state(),
        &State::Joined {
            participants: vec!["10".to_owned(), "11".to_owned()]
        }
    );
    assert!(voice.state().is_in_call());
    // The stack was handed the grant as it is, once. The lock is dropped
    // before the call is left, since a test that held it would deadlock.
    {
        let joined = stack.joined.lock().expect("a lock");
        assert_eq!(joined.len(), 1);
        assert_eq!(joined[0].url, "wss://livekit.fluxer.com");
    }

    voice.leave().expect("left");
    assert_eq!(voice.state(), &State::Left(None));

    // A call the instance says is end-to-end never reaches the stack at all.
    let encrypted = Answered {
        e2e: true,
        ..answered
    };
    assert!(voice.join(encrypted, &stack, "fluxer.com").is_err());
    assert_eq!(stack.joined.lock().expect("a lock").len(), 1);
    assert!(matches!(voice.state(), State::Left(Some(_))));
}

#[test]
fn a_peer_to_peer_call_needs_everyones_leave() {
    let mut voice = Voice::new();
    assert!(!voice.everyone_consented(&["10".to_owned(), "11".to_owned()]));
    voice.consent("10", true);
    assert!(!voice.everyone_consented(&["10".to_owned(), "11".to_owned()]));
    voice.consent("11", true);
    assert!(voice.everyone_consented(&["10".to_owned(), "11".to_owned()]));
    // Nobody to be peer-to-peer with is not a consensus.
    assert!(!voice.everyone_consented(&[]));
    assert_eq!(p2p_allowed(true, 1), Ok(false));
    assert_eq!(p2p_allowed(true, 2), Ok(true));
    assert_eq!(p2p_allowed(false, 2), Err(Failure::P2pConsentRequired));
}

#[test]
fn every_voice_failure_has_a_sentence() {
    for (code, expected) in [
        ("ACCESS_DENIED", Failure::Permission("no".to_owned())),
        ("VOICE_TIMEOUT", Failure::Timeout),
        ("VOICE_CHANNEL_FULL", Failure::Full { capacity: 0 }),
        ("VOICE_P2P_CONSENT_REQUIRED", Failure::P2pConsentRequired),
        ("VOICE_UNVERIFIED", Failure::Unverified),
        (
            "VIDEO_LIMIT_REACHED",
            Failure::Limit {
                what: "pictures",
                allowed: 1,
            },
        ),
        (
            "STREAM_LIMIT_REACHED",
            Failure::Limit {
                what: "streams",
                allowed: 1,
            },
        ),
    ] {
        assert_eq!(failure_of(code, "no"), expected, "{code}");
        assert!(!failure_of(code, "no").to_string().is_empty());
    }
    let unknown = failure_of("SOMETHING_NEW", "try later");
    assert!(unknown.to_string().contains("SOMETHING_NEW"));
}

#[test]
fn an_ice_server_prints_without_its_credentials() {
    let server: IceServer = serde_json::from_value(json!({
        "urls": ["stun:stun.example:3478"],
        "username": "user",
        "credential": "password",
    }))
    .unwrap();
    let redacted = server.redacted();
    assert_eq!(redacted.username.as_deref(), Some("<redacted>"));
    assert_eq!(redacted.credential.as_deref(), Some("<redacted>"));
    assert_eq!(redacted.urls, server.urls);
    assert!(!format!("{redacted:?}").contains("password"));
    let plain: IceServer = serde_json::from_value(json!({"urls": ["stun:x"]})).unwrap();
    assert_eq!(plain.redacted(), plain);
}

#[test]
fn a_voice_state_says_whether_anyone_can_hear_it() {
    let listening: VoiceState = serde_json::from_value(json!({
        "channel_id": "2",
        "user_id": "10",
        "self_mute": true,
    }))
    .unwrap();
    assert!(listening.is_in_call());
    assert!(!listening.is_audible());
    let talking: VoiceState = serde_json::from_value(json!({"channel_id": "2"})).unwrap();
    assert!(talking.is_audible());
    let server_muted: VoiceState =
        serde_json::from_value(json!({"channel_id": "2", "mute": true})).unwrap();
    assert!(!server_muted.is_audible());
    let left: VoiceState = serde_json::from_value(json!({})).unwrap();
    assert!(!left.is_in_call());
}

#[test]
fn a_call_reads_with_what_it_requires() {
    let call: Call = serde_json::from_value(json!({"channel_id": "2"})).unwrap();
    assert!(call.participants.is_empty());
    assert!(serde_json::from_value::<Call>(json!({})).is_err());
}
