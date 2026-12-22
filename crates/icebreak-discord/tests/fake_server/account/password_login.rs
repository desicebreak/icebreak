//! Signing in with a password: what Discord asks for on the way, what it
//! refuses, and that the password stays out of the logs.

use std::sync::{Arc, Mutex};

use icebreak_discord_api::password_login::{self, Factor, Reply, SignInChallenge, Step, Zeroizing};
use serde_json::Value;
use tokio::{sync::mpsc, task::JoinHandle};

use super::super::*;

/// The fake's made-up password.
const PASSWORD: &str = "fake-password-for-tests";
const WRONG: &str = "not-the-fake-password";
const EMAIL: &str = "alice@example.com";
const PHONE: &str = "+15555550100";

/// A sign-in under way against the fake.
struct SigningIn {
    steps: mpsc::UnboundedReceiver<Step>,
    replies: mpsc::UnboundedSender<Reply>,
    task: JoinHandle<anyhow::Result<Zeroizing<String>>>,
}

fn begin(login: &str, password: &str) -> SigningIn {
    let (shown, steps) = mpsc::unbounded_channel();
    let (replies, answered) = mpsc::unbounded_channel();
    let (login, password) = (login.to_owned(), Zeroizing::new(password.to_owned()));
    let task = tokio::spawn(async move {
        password_login::sign_in(&login, password, answered, move |step| {
            let _ = shown.send(step);
        })
        .await
    });
    SigningIn {
        steps,
        replies,
        task,
    }
}

impl SigningIn {
    async fn step(&mut self) -> Step {
        timeout(WAIT, self.steps.recv())
            .await
            .expect("no step in time")
            .expect("the sign-in ended")
    }

    async fn asked(&mut self) -> SignInChallenge {
        match self.step().await {
            Step::Challenge(challenge) => challenge,
            step => panic!("{step:?}"),
        }
    }

    fn code(&self, code: &str) {
        self.replies.send(Reply::Code(code.into())).unwrap();
    }

    fn switch_to(&self, way: &str) {
        self.replies.send(Reply::Use(way.into())).unwrap();
    }

    async fn login(self) -> String {
        let token = timeout(WAIT, self.task).await.unwrap().unwrap().unwrap();
        token.to_string()
    }

    async fn refused(self) -> String {
        let result = timeout(WAIT, self.task).await.unwrap().unwrap();
        let error = result.expect_err("Discord refused it");
        for shown in [
            format!("{error}"),
            format!("{error:#}"),
            format!("{error:?}"),
        ] {
            assert!(
                !shown.contains(PASSWORD) && !shown.contains(WRONG),
                "{shown}"
            );
        }
        error.to_string()
    }
}

fn scenario(server: &str, scenario: &str) {
    post_control(server, "/_control/password-login", scenario);
}

/// What the client sent since the scenario was set.
fn sent(server: &str) -> Vec<Value> {
    let requests = control(server, "GET", "/_control/password-logins", "");
    serde_json::from_str(&requests).unwrap()
}

fn paths(server: &str) -> Vec<String> {
    sent(server)
        .iter()
        .map(|request| request["path"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
async fn signs_in_with_a_password_by_email_and_by_phone() {
    let Fixture { _fake, server, .. } =
        Fixture::start("signs_in_with_a_password_by_email_and_by_phone").await;
    for (typed, account) in [(EMAIL, EMAIL), (" +1 (555) 555-0100 ", PHONE)] {
        scenario(server, "{}");
        assert_eq!(begin(typed, PASSWORD).login().await, client::TEST_TOKEN);
        let requests = sent(server);
        assert_eq!(requests.len(), 1, "{requests:?}");
        let request = &requests[0];
        assert_eq!(request["login"], account);
        assert_eq!(request["password_matches"], true);
        assert_eq!(request["undelete"], false);
        assert_eq!(
            request["fingerprint"],
            "1400000000000000000.fake-fingerprint"
        );
        assert_eq!(request["super_properties"], true);
        assert_eq!(request["authorization"], false);
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
async fn says_why_a_password_sign_in_was_refused() {
    let Fixture { _fake, server, .. } =
        Fixture::start("says_why_a_password_sign_in_was_refused").await;
    scenario(server, "{}");
    assert_eq!(
        begin(EMAIL, WRONG).refused().await,
        "The email, phone number or password isn't right."
    );
    assert_eq!(
        begin(EMAIL, "short").refused().await,
        "Password: Must be between 8 and 72 in length."
    );
    for (account, why) in [
        ("suspended", "Discord suspended this account."),
        ("disabled", "This account is disabled."),
        ("deletion", "This account is marked for deletion."),
        ("blocked", "Discord blocked this sign-in."),
    ] {
        scenario(server, &format!(r#"{{"account":"{account}"}}"#));
        let said = begin(EMAIL, PASSWORD).refused().await;
        assert!(said.starts_with(why), "{account}: {said}");
    }
    // A rate limit is said, not waited out and sent again.
    scenario(server, r#"{"limit":1}"#);
    assert_eq!(
        begin(EMAIL, PASSWORD).refused().await,
        "Too many tries. Wait 8 s, then try again."
    );
    assert_eq!(paths(server), ["/auth/login"]);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
async fn confirms_a_password_sign_in_with_a_code() {
    let Fixture { _fake, server, .. } =
        Fixture::start("confirms_a_password_sign_in_with_a_code").await;
    scenario(server, r#"{"mfa":["totp","sms","backup"],"webauthn":true}"#);
    let mut signing_in = begin(EMAIL, PASSWORD);
    let asked = signing_in.asked().await;
    assert_eq!(asked.factor, Factor::Authenticator);
    assert_eq!(asked.others, [Factor::Sms(None), Factor::Backup]);
    assert!(asked.passkey && asked.error.is_none());

    signing_in.code("000000");
    let asked = signing_in.asked().await;
    assert_eq!(
        asked.error.as_deref(),
        Some("That code didn't work. Check it and try again.")
    );

    // A text, sent again when asked again, and typed with a space.
    let phone = Factor::Sms(Some("+*******0100".into()));
    for _ in 0..2 {
        signing_in.switch_to("sms");
        let asked = signing_in.asked().await;
        assert_eq!(asked.factor, phone);
        assert_eq!(asked.others, [Factor::Authenticator, Factor::Backup]);
    }
    signing_in.code("654 321");
    assert_eq!(signing_in.login().await, client::TEST_TOKEN);
    let requests = sent(server);
    let last = requests.last().unwrap();
    assert_eq!(last["path"], "/auth/mfa/sms");
    assert_eq!(last["code"], "654321");
    assert_eq!(last["login_instance_id"], "fake-login-instance");
    assert_eq!(last["fingerprint"], "1400000000000000000.fake-fingerprint");
    assert_eq!(
        paths(server)
            .iter()
            .filter(|path| *path == "/auth/mfa/sms/send")
            .count(),
        2
    );

    // A backup code, typed as Discord prints it.
    scenario(server, r#"{"mfa":["totp","backup"],"limitCodes":1}"#);
    let mut signing_in = begin(EMAIL, PASSWORD);
    signing_in.asked().await;
    signing_in.switch_to("backup");
    assert_eq!(signing_in.asked().await.factor, Factor::Backup);
    signing_in.code("abcd-1234");
    let asked = signing_in.asked().await;
    assert_eq!(
        asked.error.as_deref(),
        Some("Too many tries. Wait 3 s, then try again.")
    );
    signing_in.code("abcd-1234");
    assert_eq!(signing_in.login().await, client::TEST_TOKEN);
    assert_eq!(paths(server).last().unwrap(), "/auth/mfa/backup");

    // With texts alone, one is sent at once.
    scenario(server, r#"{"mfa":["sms"]}"#);
    let mut signing_in = begin(EMAIL, PASSWORD);
    assert_eq!(signing_in.asked().await.factor, phone);
    // A ticket Discord forgot ends the sign-in.
    scenario(server, "{}");
    signing_in.code("654321");
    assert_eq!(
        signing_in.refused().await,
        "Signing in took too long. Sign in again."
    );

    // A security key alone can't be used.
    scenario(server, r#"{"webauthn":true}"#);
    let said = begin(EMAIL, PASSWORD).refused().await;
    assert!(said.contains("security key or passkey"), "{said}");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
async fn solves_a_captcha_before_a_password_sign_in() {
    let Fixture { _fake, server, .. } =
        Fixture::start("solves_a_captcha_before_a_password_sign_in").await;
    scenario(server, r#"{"captcha":true}"#);
    let mut signing_in = begin(EMAIL, PASSWORD);
    let Step::Captcha(page) = signing_in.step().await else {
        panic!("no captcha");
    };
    let status = reqwest::Client::new()
        .post(&page)
        .body("solved")
        .send()
        .await
        .unwrap()
        .status();
    assert_eq!(status, reqwest::StatusCode::NO_CONTENT);
    assert_eq!(signing_in.login().await, client::TEST_TOKEN);
    let requests = sent(server);
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0]["captcha_key"], Value::Null);
    assert_eq!(requests[1]["captcha_key"], "solved");
    assert_eq!(requests[1]["password_matches"], true);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
async fn allows_a_new_location_before_a_password_sign_in() {
    let Fixture { _fake, server, .. } =
        Fixture::start("allows_a_new_location_before_a_password_sign_in").await;
    // By the emailed link, opened in a browser.
    scenario(server, r#"{"location":"email"}"#);
    assert_eq!(
        begin(EMAIL, PASSWORD).refused().await,
        "Discord emailed you a link to allow signing in from here. Open it, then sign in again."
    );
    post_control(server, "/_control/password-login-email", "");
    assert_eq!(begin(EMAIL, PASSWORD).login().await, client::TEST_TOKEN);

    // By a texted code.
    scenario(server, r#"{"location":"phone"}"#);
    let mut signing_in = begin(PHONE, PASSWORD);
    let asked = signing_in.asked().await;
    assert_eq!(asked.factor, Factor::Location(PHONE.into()));
    signing_in.code("000000");
    assert!(signing_in.asked().await.error.is_some());
    signing_in.switch_to("location");
    assert!(signing_in.asked().await.error.is_none());
    signing_in.code("246810");
    assert_eq!(
        signing_in.refused().await,
        "This location is allowed now. Enter your password again."
    );
    assert_eq!(
        paths(server),
        [
            "/auth/login",
            "/phone-verifications/verify",
            "/phone-verifications/resend",
            "/phone-verifications/verify",
            "/auth/authorize-ip",
        ]
    );
    assert_eq!(begin(PHONE, PASSWORD).login().await, client::TEST_TOKEN);
}

/// Everything logged, at every level, by Icebreak and what it links.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Log {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
async fn keeps_the_password_out_of_every_log() {
    let log = Log::default();
    let writer = log.clone();
    tracing_subscriber::fmt()
        .with_max_level(tracing_subscriber::filter::LevelFilter::TRACE)
        .with_writer(move || writer.clone())
        .try_init()
        .expect("no other test sets the logger");
    let Fixture { _fake, server, .. } = Fixture::start("keeps_the_password_out_of_every_log").await;
    scenario(server, "{}");
    begin(EMAIL, WRONG).refused().await;
    scenario(server, r#"{"captcha":true,"mfa":["totp"]}"#);
    let mut signing_in = begin(EMAIL, PASSWORD);
    let Step::Captcha(page) = signing_in.step().await else {
        panic!("no captcha");
    };
    let browser = reqwest::Client::new();
    browser.post(&page).body("solved").send().await.unwrap();
    signing_in.asked().await;
    signing_in.code("123456");
    signing_in.login().await;

    let log = String::from_utf8_lossy(&log.0.lock().unwrap()).into_owned();
    assert!(log.contains("/auth/login"), "the requests were logged");
    assert!(!log.contains(PASSWORD), "the password is in a log");
    assert!(!log.contains(WRONG), "a wrong password is in a log");
}
