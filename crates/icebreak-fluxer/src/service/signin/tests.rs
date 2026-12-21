use super::*;
use crate::instance::{Limits, RawEndpoints};

/// An instance that asks for a CAPTCHA on the first post and takes the
/// second, which is what chat.desu.re does.
struct Chaltenged {
    challenge: Value,
    posts: std::sync::Mutex<Vec<Option<String>>>,
}

impl Transport for Chaltenged {
    fn execute(
        &self,
        request: &crate::http::Request,
        _bounds: &Bounds,
    ) -> Result<crate::http::Response, Error> {
        assert!(request.url.ends_with("/auth/login"), "{}", request.url);
        let token = request
            .headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("X-Captcha-Token"))
            .map(|(_, value)| value.clone());
        self.posts.lock().expect("posts").push(token.clone());
        match token {
            None => Ok(crate::http::Response {
                status: 400,
                headers: Vec::new(),
                body: serde_json::json!({
                    "code": "CAPTCHA_REQUIRED",
                    "message": "Verification required. Try again.",
                    "altcha_challenge": self.challenge,
                })
                .to_string()
                .into_bytes(),
            }),
            Some(_) => Ok(crate::http::Response {
                status: 200,
                headers: Vec::new(),
                body: br#"{"token":"token-ann"}"#.to_vec(),
            }),
        }
    }
}

/// A challenge whose key, after `counter`, starts with the prefix the
/// instance published, built the way an instance builds one.
fn challenge() -> Value {
    let nonce = "00112233445566778899aabbccddeeff";
    let salt = "fedcba98765432100123456789abcdef";
    let mut password = crate::auth::tests::unhex(nonce).expect("hex");
    password.extend_from_slice(&7u32.to_be_bytes());
    let digest = crate::auth::tests::pbkdf2(&password, salt, 1);
    serde_json::json!({
        "parameters": {
            "algorithm": "PBKDF2/SHA-256",
            "nonce": nonce,
            "salt": salt,
            "cost": 1,
            "keyLength": 32,
            "keyPrefix": digest,
        },
        "signature": "sig",
    })
}

fn instance() -> Discovered {
    let origin = Origin::parse("https://fluxer.com", AddressPolicy::default()).expect("origin");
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
        endpoints: endpoints.validate(&origin).expect("endpoints"),
        features: crate::instance::Features {
            captcha: crate::instance::Captcha::Altcha,
            ..crate::instance::Features::default()
        },
        limits: Limits::default(),
    }
}

#[test]
fn a_challenge_is_solved_and_the_same_post_answers_it() {
    let discovered = instance();
    let origin = discovered.origin.clone();
    let mut sign_in = SignIn {
        flow: Flow::start(discovered.clone()),
        origin,
        discovered,
        ticket: None,
    };
    let transport = Chaltenged {
        challenge: challenge(),
        posts: std::sync::Mutex::new(Vec::new()),
    };
    let step = sign_in
        .spend(
            Secret::new("hunter2".to_owned()),
            "ann",
            None,
            None,
            &transport,
        )
        .expect("a step");
    assert!(
        matches!(step, Step::SignedIn(_)),
        "the challenge was answered rather than shown: {step:?}"
    );
    // Two posts: the one that asked, and the one carrying the answer.
    assert_eq!(transport.posts.lock().expect("posts").len(), 2);
}

/// An instance that asks for a second factor, as Fluxer's does: the
/// password answers with a ticket, and the code is sent with it.
struct TwoFactor {
    posts: std::sync::Mutex<Vec<(String, Value)>>,
}

impl Transport for TwoFactor {
    fn execute(
        &self,
        request: &crate::http::Request,
        _bounds: &Bounds,
    ) -> Result<crate::http::Response, Error> {
        let body: Value =
            serde_json::from_slice(request.body.as_deref().unwrap_or_default()).expect("json");
        self.posts
            .lock()
            .expect("posts")
            .push((request.url.clone(), body.clone()));
        let (status, answer) = if request.url.ends_with("/auth/login") {
            (
                200,
                serde_json::json!({"mfa": true, "ticket": "t-1", "totp": true}),
            )
        } else if body["ticket"] != "t-1" || body["code"] != "123456" {
            (
                400,
                serde_json::json!({"code": "INVALID_FORM_BODY", "message": "invalid code"}),
            )
        } else {
            (
                200,
                serde_json::json!({"token": "token-ann", "user_id": "10"}),
            )
        };
        Ok(crate::http::Response {
            status,
            headers: Vec::new(),
            body: answer.to_string().into_bytes(),
        })
    }
}

#[test]
fn a_code_goes_with_the_ticket_and_a_wrong_one_can_be_typed_again() {
    let discovered = Discovered {
        features: crate::instance::Features::default(),
        ..instance()
    };
    let origin = discovered.origin.clone();
    let mut sign_in = SignIn {
        flow: Flow::start(discovered.clone()),
        origin,
        discovered,
        ticket: None,
    };
    let transport = TwoFactor {
        posts: std::sync::Mutex::new(Vec::new()),
    };
    let step = sign_in
        .spend(
            Secret::new("hunter2".to_owned()),
            "ann",
            None,
            None,
            &transport,
        )
        .expect("a step");
    assert!(matches!(step, Step::Mfa(_)), "{step:?}");
    assert!(sign_in.wants_code());

    let step = sign_in
        .spend_code(Secret::new("000000".to_owned()), &transport)
        .expect("a step");
    assert!(
        matches!(&step, Step::Failed(why) if why == "That code didn't work. Try again."),
        "{step:?}"
    );
    assert!(sign_in.wants_code(), "a wrong code leaves the step open");

    let step = sign_in
        .spend_code(Secret::new(" 123456 ".to_owned()), &transport)
        .expect("a step");
    assert!(matches!(step, Step::SignedIn(_)), "{step:?}");
    assert!(!sign_in.wants_code());
    let posts = transport.posts.lock().expect("posts");
    assert!(
        posts[1].0.ends_with("/auth/login/mfa/totp"),
        "{}",
        posts[1].0
    );
    assert_eq!(posts[2].1["ticket"], "t-1");
    assert!(posts[2].1.get("password").is_none());
}

#[test]
fn an_answer_with_no_session_is_a_refusal_not_a_second_factor() {
    assert!(matches!(
        read_outcome(Ok(serde_json::json!({}))),
        LoginOutcome::Refused(_)
    ));
    assert!(matches!(
        read_outcome(Ok(serde_json::json!({"mfa": false}))),
        LoginOutcome::Refused(_)
    ));
}
