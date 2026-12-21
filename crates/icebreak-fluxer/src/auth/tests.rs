use super::*;
use crate::instance::{AddressPolicy, Limits, Origin, RawEndpoints};

fn discovered(identity: Identity, captcha: Captcha) -> Discovered {
    let origin = Origin::parse("https://fluxer.com", AddressPolicy::default()).unwrap();
    let endpoints = RawEndpoints {
        api_public: Some("https://fluxer.com".to_owned()),
        gateway: Some("wss://fluxer.com/gateway".to_owned()),
        media: Some("https://fluxer.com/media".to_owned()),
        static_cdn: Some("https://fluxer.com/static".to_owned()),
        marketing: Some("https://fluxer.com".to_owned()),
        ..RawEndpoints::default()
    };
    Discovered {
        origin: origin.clone(),
        version: 1,
        endpoints: endpoints.validate(&origin).unwrap(),
        features: Features {
            account_identity: identity,
            captcha,
            registration: crate::instance::Registration::Invite,
            ..Features::default()
        },
        limits: Limits::default(),
    }
}

#[test]
fn a_session_never_prints_its_token() {
    let session = Session::new("very-secret");
    assert!(!format!("{session:?}").contains("very-secret"));
    assert!(format!("{session:?}").contains("<redacted>"));
    assert_eq!(session.token.expose(), "very-secret");
}

#[test]
fn a_login_request_never_prints_its_password() {
    let identity = LoginIdentity::Username("ann".to_owned());
    let request = LoginRequest::new(&identity, Secret::new("hunter2"))
        .with_mfa(Secret::new("123456"))
        .with_captcha(Secret::new("solution"));
    let debug = format!("{request:?}");
    assert!(!debug.contains("hunter2"), "{debug}");
    assert!(!debug.contains("123456"), "{debug}");
    assert!(!debug.contains("solution"), "{debug}");

    // The body does carry them: it is what Fluxer is sent.
    let json = request.json();
    assert_eq!(json["login"], "ann");
    assert_eq!(json["password"], "hunter2");
    assert_eq!(json["mfa_code"], "123456");
    assert_eq!(json["captcha_token"], "solution");
    assert_eq!(json.to_string().matches("login").count(), 1);
}

#[test]
fn a_bare_login_request_carries_no_second_step() {
    let identity = LoginIdentity::Username("ann".to_owned());
    let json = LoginRequest::new(&identity, Secret::new("p")).json();
    assert!(json.get("mfa_code").is_none());
    assert!(json.get("captcha_token").is_none());
}

#[test]
fn the_identity_follows_the_instance() {
    let email = LoginIdentity::parse("ann@example.com", Identity::UsernameOrEmail).unwrap();
    assert_eq!(email, LoginIdentity::Email("ann@example.com".to_owned()));
    let name = LoginIdentity::parse("  ann ", Identity::UsernameOrEmail).unwrap();
    assert_eq!(name, LoginIdentity::Username("ann".to_owned()));

    assert!(LoginIdentity::parse("ann", Identity::Email).is_err());
    assert!(LoginIdentity::parse("ann@example.com", Identity::Username).is_err());
    assert!(LoginIdentity::parse("ann@example.com", Identity::Email).is_ok());
    assert!(LoginIdentity::parse("", Identity::UsernameOrEmail).is_err());
    assert!(LoginIdentity::parse("   ", Identity::Username).is_err());
    assert!(LoginIdentity::parse("@example.com", Identity::Email).is_err());
    assert!(LoginIdentity::parse("ann@", Identity::Email).is_err());
    assert!(LoginIdentity::parse("an\nn", Identity::Username).is_err());
    assert!(LoginIdentity::parse(&"a".repeat(255), Identity::Username).is_err());
    // What this build does not know is a user name, which the instance
    // refuses if it wanted something else.
    assert!(LoginIdentity::parse("ann", Identity::Unknown).is_ok());
}

#[test]
fn only_a_user_session_may_call_a_route() {
    assert!(Credential::User.require_user().is_ok());
    for credential in [Credential::Bot, Credential::OAuth2, Credential::Admin] {
        let error = credential.require_user().expect_err("not a person's");
        assert!(error.to_string().contains("Icebreak signs in as a person"));
    }
}

#[test]
fn signing_in_goes_through_its_steps() {
    let flow = Flow::start(discovered(Identity::UsernameOrEmail, Captcha::None));
    let flow = flow
        .begin(LoginIdentity::Username("ann".to_owned()))
        .expect("a start");
    assert!(matches!(flow, Flow::SigningIn { .. }));

    let flow = flow
        .answered(LoginOutcome::Mfa(MfaChallenge::Totp { expiry_ms: 30_000 }))
        .expect("a code is asked for");
    assert!(matches!(flow, Flow::Mfa { .. }));
    assert!(!flow.is_finished());

    let flow = flow
        .answered(LoginOutcome::SignedIn(Session::new("token")))
        .expect("signed in");
    assert!(flow.is_finished());
    match flow {
        Flow::SignedIn { session } => assert_eq!(session.token.expose(), "token"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_flow_that_is_not_waiting_is_refused() {
    let flow = Flow::start(discovered(Identity::Username, Captcha::None));
    // Nothing has been typed, so there is nothing to answer.
    assert!(
        flow.answered(LoginOutcome::SignedIn(Session::new("t")))
            .is_err()
    );

    let flow = flow
        .begin(LoginIdentity::Username("ann".to_owned()))
        .unwrap();
    // A start cannot be started again.
    assert!(
        flow.begin(LoginIdentity::Username("ann".to_owned()))
            .is_err()
    );

    let cancelled = Flow::Cancelled;
    assert!(cancelled.is_finished());
    assert!(
        cancelled
            .begin(LoginIdentity::Username("ann".to_owned()))
            .is_err()
    );
}

#[test]
fn a_captcha_and_an_unverifiable_instance_stop_the_flow() {
    let unsupported = Flow::start(discovered(Identity::Username, Captcha::Unsupported));
    let error = unsupported
        .begin(LoginIdentity::Username("ann".to_owned()))
        .expect_err("a CAPTCHA Icebreak cannot answer");
    assert!(error.to_string().contains("cannot answer"));

    let challenge = serde_json::json!({"parameters": {"algorithm": "PBKDF2/SHA-256"}});
    let captcha = Flow::start(discovered(Identity::Username, Captcha::Altcha))
        .begin(LoginIdentity::Username("ann".to_owned()))
        .unwrap()
        .answered(LoginOutcome::Captcha(Box::new(challenge.clone())))
        .expect_err("a challenge");
    assert_eq!(captcha, Error::CaptchaRequired(Box::new(challenge)));
}

#[test]
fn a_security_key_is_asked_of_the_platform_and_answered_by_it() {
    let flow = Flow::start(discovered(Identity::Username, Captcha::None))
        .begin(LoginIdentity::Username("ann".to_owned()))
        .unwrap();
    // The challenge reaches the platform's own API as it came, and the
    // flow waits for the answer rather than refusing the account.
    let request = webauthn::Request {
        challenge: "AAECAwQFBgc".to_owned(),
        rp_id: "fluxer.com".to_owned(),
        allow_credentials: Vec::new(),
        timeout_ms: 60_000,
        user_verification: webauthn::UserVerification::Preferred,
    };
    let next = flow
        .answered(LoginOutcome::Mfa(MfaChallenge::WebAuthn(request.clone())))
        .expect("a key can be asked");
    match next {
        Flow::Mfa {
            challenge: MfaChallenge::WebAuthn(asked),
            ..
        } => assert_eq!(asked, request),
        other => panic!("{other:?}"),
    }
    assert!(MfaChallenge::WebAuthn(request).is_answerable());
    assert!(MfaChallenge::Recovery.is_answerable());
}

#[test]
fn unverified_and_single_sign_on_are_states_of_their_own() {
    let flow = Flow::start(discovered(Identity::Username, Captcha::None))
        .begin(LoginIdentity::Username("ann".to_owned()))
        .unwrap();
    let sso = flow
        .answered(LoginOutcome::Sso {
            url: "https://fluxer.com/sso?state=xyz".to_owned(),
            state: "xyz".to_owned(),
        })
        .unwrap();
    match &sso {
        Flow::Sso { state, identity } => {
            assert_eq!(state, "xyz");
            assert_eq!(identity.as_str(), "ann");
        }
        other => panic!("{other:?}"),
    }
    assert!(!sso.is_finished());

    let unverified = flow
        .answered(LoginOutcome::Unverified)
        .expect("a state to show");
    assert!(unverified.is_finished());
    assert!(matches!(unverified, Flow::Failed(_)));
}

#[test]
fn sudo_mode_expires_and_carries_its_own_header() {
    let sudo = Sudo {
        jwt: Secret::new("proof"),
        expires_at_ms: 1_000,
    };
    assert!(sudo.is_valid(999));
    assert!(!sudo.is_valid(1_000));
    assert!(!sudo.is_valid(1_001));
    let (name, value) = sudo.header();
    assert_eq!(name, "X-Fluxer-Sudo-Mode-JWT");
    assert_eq!(value, "proof");
    assert!(!format!("{sudo:?}").contains("proof"));
}

#[test]
fn a_session_record_names_the_account_it_belongs_to() {
    let record = SessionRecord {
        account: crate::id::FluxerAccountId::new(),
        instance: crate::id::FluxerInstanceKey::official(),
        user: crate::id::FluxerUserId::parse("10").unwrap(),
        sudo_until_ms: None,
    };
    let key = record.keyring_entry();
    let other = SessionRecord {
        account: crate::id::FluxerAccountId::new(),
        ..record
    };
    assert_ne!(key, other.keyring_entry());
    assert!(key.starts_with("icebreak-fluxer:"));
    assert!(!key.contains("token"));
}

/// The bytes a hex string spells, for the tests in `service::signin` too.
pub(crate) fn unhex(text: &str) -> Option<Vec<u8>> {
    hex::decode(text).ok()
}

/// The hex a derived key spells.
pub(crate) fn pbkdf2(password: &[u8], salt: &str, rounds: u32) -> String {
    hex::encode(super::pbkdf2_sha256(password, &unhex(salt).expect("hex"), rounds).0)
}

/// A v2 challenge whose key prefix the counter `number` produces, built the
/// way an instance builds one.
fn challenge_for(number: u64, algorithm: &str) -> serde_json::Value {
    let nonce = "00112233445566778899aabbccddeeff";
    let salt = "fedcba98765432100123456789abcdef";
    let mut password = unhex(nonce).expect("hex");
    password.extend_from_slice(&u32::try_from(number).expect("a counter").to_be_bytes());
    let digest = pbkdf2_sha256(&password, &unhex(salt).expect("hex"), 1).0;
    serde_json::json!({
        "parameters": {
            "algorithm": algorithm,
            "nonce": nonce,
            "salt": salt,
            "cost": 1,
            "keyLength": 32,
            "keyPrefix": hex::encode(&digest[..4]),
        },
        "signature": "sig",
    })
}

#[test]
fn the_key_derivation_is_the_one_the_instance_names() {
    // RFC 8018's own vectors for PBKDF2-HMAC-SHA-256, and one derived from
    // chat.desu.re's challenge: the counter that spells its key prefix.
    assert_eq!(
        hex::encode(pbkdf2_sha256(b"password", b"salt", 1).0),
        "120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b"
    );
    assert_eq!(
        hex::encode(pbkdf2_sha256(b"password", b"salt", 2).0),
        "ae4d0c95af6b46d32d0adff928f06dd02a303f8ef3c251dfd6e2d85a95474c43"
    );
    assert_eq!(
        hex::encode(pbkdf2_sha256(b"password", b"salt", 4096).0),
        "c5e478d59288c841aa530db6845c4c8d962893a001ce4e11a4963873aa98134a"
    );
    // A round of zero is one, as the RFC requires, not none.
    assert_eq!(
        pbkdf2_sha256(b"password", b"salt", 0).0,
        pbkdf2_sha256(b"password", b"salt", 1).0
    );

    let mut password = unhex("df4545b1d8f099a3583b511da494c7d1").expect("hex");
    password.extend_from_slice(&972u32.to_be_bytes());
    let derived = pbkdf2_sha256(
        &password,
        &unhex("e5be49cfb392023a2eb3ffd4a00e124f").expect("hex"),
        5000,
    );
    assert!(hex::encode(derived.0).starts_with("9087caf85af375e51122bcd8c79e20c7"));
}

#[test]
fn an_altcha_v2_challenge_is_solved() {
    let challenge = challenge_for(37, "PBKDF2/SHA-256");
    let solution =
        solve_altcha(&challenge, std::time::Duration::from_secs(30)).expect("a solution");
    assert_eq!(solution.number, 37);
    let printed = format!("{:?}", solution.token);
    assert!(!printed.contains(solution.token.expose()));

    // The token carries the challenge back as it arrived, and the answer.
    let raw = STANDARD
        .decode(solution.token.expose())
        .ok()
        .expect("base64");
    let json: serde_json::Value = serde_json::from_slice(&raw).unwrap();
    assert_eq!(json["challenge"], challenge);
    assert_eq!(json["solution"]["counter"], 37);
    assert_eq!(json["solution"]["derivedKey"].as_str().unwrap().len(), 64);

    // A counter of zero is a solution too, and the first one tried.
    assert_eq!(
        solve_altcha(
            &challenge_for(0, "PBKDF2/SHA-256"),
            std::time::Duration::from_secs(30)
        )
        .unwrap()
        .number,
        0
    );
}

#[test]
fn an_unsolvable_challenge_is_refused() {
    let other_algorithm = solve_altcha(
        &challenge_for(7, "SHA-512"),
        std::time::Duration::from_secs(30),
    )
    .expect_err("an algorithm Icebreak cannot solve");
    assert!(other_algorithm.to_string().contains("SHA-512"));

    // A prefix nothing reaches runs out of time rather than spinning.
    let mut unreachable = challenge_for(999, "PBKDF2/SHA-256");
    unreachable["parameters"]["keyPrefix"] = serde_json::json!("f".repeat(64));
    assert!(matches!(
        solve_altcha(&unreachable, std::time::Duration::from_millis(50)).unwrap_err(),
        Error::CaptchaRequired(_)
    ));

    // A challenge with no parameters, or ones that are not hex, is refused
    // rather than guessed at.
    assert!(solve_altcha(&serde_json::json!({}), std::time::Duration::from_secs(1)).is_err());
    let mut garbage = challenge_for(7, "PBKDF2/SHA-256");
    garbage["parameters"]["nonce"] = serde_json::json!("!!!");
    assert!(solve_altcha(&garbage, std::time::Duration::from_secs(1)).is_err());
    let mut short = challenge_for(7, "PBKDF2/SHA-256");
    short["parameters"]["keyLength"] = serde_json::json!(64);
    assert!(solve_altcha(&short, std::time::Duration::from_secs(1)).is_err());
}
