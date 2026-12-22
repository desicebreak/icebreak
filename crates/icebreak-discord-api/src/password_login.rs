//! Signing in with an email address or phone number and a password, as
//! Discord's login page does (https://docs.discord.food/authentication):
//! `POST /auth/login`, then whatever it asks for, a captcha, a code for two
//! steps verification, or one texted to allow a new location.
//!
//! The password lives only for the first request: it is wiped once that
//! request's body is made, and the body once Discord has answered. What
//! follows carries the ticket Discord gave. Nothing here logs what was
//! typed. Dropping the future cancels the sign-in.

use anyhow::{Context, Result, bail};
use bytes::Bytes;
pub use icebreak_model::sign_in::{Factor, SignInChallenge};
use serde::Serialize;
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedReceiver;
/// What the password is held in, wiped as it drops.
pub use zeroize::Zeroizing;

use crate::{
    api::{Api, Rejected},
    captcha,
};

/// What the window is asked to do while signing in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// Discord wants a captcha solved: the page with it, to open in the
    /// browser.
    Captcha(String),
    /// A code is wanted, which comes back as a [`Reply`].
    Challenge(SignInChallenge),
}

/// What the person does with a [`Step::Challenge`].
pub enum Reply {
    /// The code typed.
    Code(String),
    /// Another way to confirm, by its [`Factor::key`]: the same again sends
    /// its text again.
    Use(String),
}

/// The body of `POST /auth/login`, borrowing what was typed.
#[derive(Serialize)]
struct Credentials<'a> {
    login: &'a str,
    password: &'a str,
    undelete: bool,
    login_source: Option<&'a str>,
    gift_code_sku_id: Option<&'a str>,
}

/// Signs in, returning the login to keep. `step` hears what the window is to
/// show, and `replies` answers its challenges.
pub async fn sign_in(
    login: &str,
    password: Zeroizing<String>,
    replies: UnboundedReceiver<Reply>,
    step: impl FnMut(Step),
) -> Result<Zeroizing<String>> {
    let login = normalized(login);
    let api = Api::anonymous()?;
    api.learn_build_number().await;
    let fingerprint = api.fingerprint().await;
    let body = credentials(&login, &password)?;
    drop(password);
    let mut session = Session {
        api,
        fingerprint,
        replies,
        step,
    };
    match session.post("/auth/login", body).await {
        Ok(answer) if answer["mfa"] == true => session.second_factor(&answer).await,
        Ok(answer) => token(&answer),
        Err(error) if error.downcast_ref() == Some(&Rejected::VerifyPhone) => {
            session.verify_location(&login).await
        }
        Err(error) => Err(error),
    }
}

/// A phone number without the spaces and dashes people write it with, as
/// Discord takes it; an email address as typed.
fn normalized(login: &str) -> String {
    let login = login.trim();
    let phone = login.starts_with('+')
        && login
            .chars()
            .all(|c| c.is_ascii_digit() || "+ -().".contains(c));
    if phone {
        login
            .chars()
            .filter(|c| c.is_ascii_digit() || *c == '+')
            .collect()
    } else {
        login.to_owned()
    }
}

/// The login request's body, in memory that is wiped when the request is
/// done with it.
fn credentials(login: &str, password: &str) -> Result<Bytes> {
    // Room for every character escaped, so the buffer never moves and leaves
    // a copy behind.
    let mut body = Zeroizing::new(Vec::with_capacity(6 * (login.len() + password.len()) + 128));
    serde_json::to_writer(
        &mut *body,
        &Credentials {
            login,
            password,
            undelete: false,
            login_source: None,
            gift_code_sku_id: None,
        },
    )
    .context("could not write the sign-in")?;
    Ok(Bytes::from_owner(body))
}

/// The login in an answer that completed a sign-in.
fn token(answer: &Value) -> Result<Zeroizing<String>> {
    match answer["token"].as_str() {
        Some(token) if !token.is_empty() && !token.contains(char::is_whitespace) => {
            Ok(Zeroizing::new(token.to_owned()))
        }
        _ => bail!("Discord didn't hand over the login."),
    }
}

/// A code as typed, without the spaces and dashes it is printed with.
fn typed(code: &str) -> String {
    code.chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect()
}

struct Session<S> {
    api: Api,
    fingerprint: Option<String>,
    replies: UnboundedReceiver<Reply>,
    step: S,
}

impl<S: FnMut(Step)> Session<S> {
    /// Posts `body`, showing each captcha Discord asks for first.
    async fn post(&mut self, path: &str, body: Bytes) -> Result<Value> {
        let (api, fingerprint, step) = (&self.api, self.fingerprint.as_deref(), &mut self.step);
        captcha::solving(
            |solved| {
                let body = body.clone();
                async move {
                    api.sign_in_post(path, body, fingerprint, solved.as_ref())
                        .await
                }
            },
            |page| step(Step::Captcha(page.to_owned())),
        )
        .await
    }

    async fn post_json(&mut self, path: &str, body: &Value) -> Result<Value> {
        self.post(path, Bytes::from(body.to_string())).await
    }

    /// Asks the window for a code, and waits for what the person does.
    async fn ask(&mut self, challenge: SignInChallenge) -> Result<Reply> {
        (self.step)(Step::Challenge(challenge));
        self.replies.recv().await.context("Signing in was stopped.")
    }

    /// Two steps verification, on the ticket `answer` carries: a code by
    /// one of the ways it offers, until Discord takes one.
    async fn second_factor(&mut self, answer: &Value) -> Result<Zeroizing<String>> {
        let ticket = answer["ticket"]
            .as_str()
            .context("Discord sent no ticket to confirm with.")?
            .to_owned();
        let instance = answer["login_instance_id"].as_str().map(str::to_owned);
        let ways: Vec<Factor> = [
            ("totp", Factor::Authenticator),
            ("sms", Factor::Sms(None)),
            ("backup", Factor::Backup),
        ]
        .into_iter()
        .filter_map(|(name, way)| (answer[name] == true).then_some(way))
        .collect();
        let passkey = answer["webauthn"].is_string();
        let Some(mut at) = ways.first().cloned() else {
            bail!(
                "This account confirms only with a security key or passkey, which Icebreak can't use. Sign in with the QR code or a token."
            );
        };
        let mut error = None;
        if matches!(at, Factor::Sms(_)) {
            (at, error) = self.text_code(&ticket).await;
        }
        loop {
            let others = ways
                .iter()
                .filter(|way| way.key() != at.key())
                .cloned()
                .collect();
            let challenge = SignInChallenge {
                factor: at.clone(),
                others,
                passkey,
                error: error.take(),
            };
            match self.ask(challenge).await? {
                Reply::Use(name) => match ways.iter().find(|way| way.key() == name) {
                    Some(Factor::Sms(_)) => (at, error) = self.text_code(&ticket).await,
                    Some(way) => at = way.clone(),
                    None => {}
                },
                Reply::Code(code) => {
                    let path = match at {
                        Factor::Sms(_) => "/auth/mfa/sms",
                        Factor::Backup => "/auth/mfa/backup",
                        _ => "/auth/mfa/totp",
                    };
                    let body = json!({
                        "ticket": ticket,
                        "code": typed(&code),
                        "login_instance_id": instance,
                        "login_source": null,
                        "gift_code_sku_id": null,
                    });
                    match self.post_json(path, &body).await {
                        Ok(answer) => return token(&answer),
                        Err(refused) if ends(&refused) => return Err(refused),
                        Err(refused) => error = Some(refused.to_string()),
                    }
                }
            }
        }
    }

    /// Has Discord text a code for `ticket`: the way to confirm with it, and
    /// why the text didn't go.
    async fn text_code(&mut self, ticket: &str) -> (Factor, Option<String>) {
        let body = json!({"ticket": ticket});
        match self.post_json("/auth/mfa/sms/send", &body).await {
            Ok(answer) => (
                Factor::Sms(answer["phone"].as_str().map(str::to_owned)),
                None,
            ),
            Err(error) => (Factor::Sms(None), Some(error.to_string())),
        }
    }

    /// Discord doesn't know this location and texted `phone` a code: it is
    /// traded for a token that allows the location. The password is gone by
    /// now, so the person signs in again after it.
    async fn verify_location(&mut self, phone: &str) -> Result<Zeroizing<String>> {
        let mut error = None;
        loop {
            let challenge = SignInChallenge {
                factor: Factor::Location(phone.to_owned()),
                others: Vec::new(),
                passkey: false,
                error: error.take(),
            };
            let done = match self.ask(challenge).await? {
                Reply::Use(_) => self
                    .post_json("/phone-verifications/resend", &json!({"phone": phone}))
                    .await
                    .map(|_| false),
                Reply::Code(code) => self
                    .allow_location(phone, &typed(&code))
                    .await
                    .map(|()| true),
            };
            match done {
                Ok(true) => bail!("This location is allowed now. Enter your password again."),
                Ok(false) => {}
                Err(refused) => error = Some(refused.to_string()),
            }
        }
    }

    async fn allow_location(&mut self, phone: &str, code: &str) -> Result<()> {
        let body = json!({"phone": phone, "code": code});
        let verified = self.post_json("/phone-verifications/verify", &body).await?;
        let token = verified["token"]
            .as_str()
            .context("Discord didn't confirm the code.")?;
        self.post_json("/auth/authorize-ip", &json!({"token": token}))
            .await
            .map(drop)
    }
}

/// Whether a refused code ends the sign-in, rather than asking again.
fn ends(error: &anyhow::Error) -> bool {
    matches!(
        error.downcast_ref(),
        Some(
            Rejected::Expired
                | Rejected::Suspended
                | Rejected::Disabled
                | Rejected::Deleting
                | Rejected::Blocked
        )
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_phone_number_is_sent_without_its_punctuation() {
        assert_eq!(normalized(" +1 (555) 123-4567 "), "+15551234567");
        assert_eq!(
            normalized("alice.smith+x@example.com"),
            "alice.smith+x@example.com"
        );
        assert_eq!(normalized("555 1234"), "555 1234");
    }

    #[test]
    fn the_request_body_escapes_without_growing() {
        let password = "\u{1}\"\\".repeat(20);
        let body = credentials("a@b.c", &password).unwrap();
        let read: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(read["password"], password.as_str());
        assert!(body.len() <= 6 * (5 + password.len()) + 128);
    }

    #[test]
    fn codes_are_sent_as_digits_and_letters() {
        assert_eq!(typed("1234-abcd "), "1234abcd");
        assert_eq!(typed("123 456"), "123456");
    }
}
