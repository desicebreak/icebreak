//! The requests of a password sign-in, made without a login
//! (https://docs.discord.food/authentication). Each is sent once, as the
//! person asked for it: none goes again after a rate limit, and a captcha is
//! the caller's to show ([`crate::captcha::solving`]). A refusal comes back
//! as [`Rejected`], which says what to do next.

use bytes::Bytes;

use super::*;

/// How long one of these requests may take.
const WAIT: std::time::Duration = std::time::Duration::from_secs(60);

/// How long the fingerprint may take, without which signing in goes on.
const FINGERPRINT_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

/// Why Discord didn't let a sign-in go on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rejected {
    /// The email, phone number or password isn't right.
    WrongLogin,
    /// A new location: the link Discord emailed allows it.
    CheckEmail,
    /// A new location: the code Discord texted allows it.
    VerifyPhone,
    /// The code wasn't taken; another may be.
    WrongCode,
    /// The ticket ran out, so signing in starts again.
    Expired,
    Suspended,
    Disabled,
    Deleting,
    /// Discord's anti-abuse systems turned the request away.
    Blocked,
    /// Too many tries: the seconds to wait.
    Wait(u64),
    /// In Discord's own words.
    Other(String),
}

impl std::fmt::Display for Rejected {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::WrongLogin => "The email, phone number or password isn't right.",
            Self::CheckEmail => {
                "Discord emailed you a link to allow signing in from here. Open it, then sign in again."
            }
            Self::VerifyPhone => "Discord texted you a code to allow signing in from here.",
            Self::WrongCode => "That code didn't work. Check it and try again.",
            Self::Expired => "Signing in took too long. Sign in again.",
            Self::Suspended => {
                "Discord suspended this account. You can appeal in Discord's app or website."
            }
            Self::Disabled => {
                "This account is disabled. Sign in with Discord's app or website to restore it."
            }
            Self::Deleting => {
                "This account is marked for deletion. Sign in with Discord's app or website to keep it."
            }
            Self::Blocked => "Discord blocked this sign-in. Try the QR code instead.",
            Self::Wait(seconds) => {
                return write!(f, "Too many tries. Wait {seconds} s, then try again.");
            }
            Self::Other(message) => message,
        })
    }
}

impl std::error::Error for Rejected {}

impl Api {
    /// The fingerprint Discord's web client carries through a sign-in, if
    /// Discord gives one.
    pub(crate) async fn fingerprint(&self) -> Option<String> {
        let answer = self
            .request(Method::GET, "/experiments")
            .timeout(FINGERPRINT_WAIT)
            .send()
            .await
            .and_then(Response::error_for_status);
        match answer {
            Ok(response) => body(response).await["fingerprint"]
                .as_str()
                .map(str::to_owned),
            Err(error) => {
                tracing::debug!(error = %error.without_url(), "Discord gave no fingerprint");
                None
            }
        }
    }

    /// Posts `body`, JSON, to one of the sign-in's routes, with the
    /// `solution` of the captcha it asked for. `body` isn't copied into
    /// anything that outlives the request.
    pub(crate) async fn sign_in_post(
        &self,
        path: &str,
        body: Bytes,
        fingerprint: Option<&str>,
        solved: Option<&(Captcha, String)>,
    ) -> Result<Value> {
        let mut request = self
            .request(Method::POST, path)
            .header(header::CONTENT_TYPE, "application/json")
            .timeout(WAIT)
            .body(body);
        if let Some(fingerprint) = fingerprint {
            request = request.header("X-Fingerprint", fingerprint);
        }
        if let Some((captcha, solution)) = solved {
            for (name, value) in captcha.headers(solution) {
                request = request.header(name, value);
            }
        }
        let response = request.send().await.context("Can't reach Discord.")?;
        let status = response.status();
        // The route and how it went only: never what was sent or came back.
        tracing::debug!(path, %status, "Discord answered a sign-in request");
        if status == StatusCode::NO_CONTENT {
            return Ok(Value::Null);
        }
        if status.is_success() {
            return read_json(response, JSON_LIMIT).await;
        }
        Err(rejection(status, &super::body(response).await))
    }
}

/// What a refused sign-in request's body says.
fn rejection(status: StatusCode, body: &Value) -> anyhow::Error {
    if status == StatusCode::BAD_REQUEST && body["captcha_key"].is_array() {
        return match Captcha::from_body(body) {
            Some(captcha) => captcha.into(),
            None => Rejected::Other(
                "Discord asked for a check Icebreak can't show. Use the QR code or a token.".into(),
            )
            .into(),
        };
    }
    let rejected = if status == StatusCode::TOO_MANY_REQUESTS {
        Rejected::Wait(body["retry_after"].as_f64().unwrap_or(1.0).ceil() as u64)
    } else if body["suspended_user_token"].is_string() {
        // The token only appeals the suspension; it isn't kept.
        Rejected::Suspended
    } else {
        match body["code"].as_u64() {
            Some(70007) => Rejected::VerifyPhone,
            Some(20011) => Rejected::Deleting,
            Some(20013) => Rejected::Disabled,
            Some(mfa::INVALID_MFA) => Rejected::WrongCode,
            Some(60006) => Rejected::Expired,
            Some(10008) if status == StatusCode::FORBIDDEN => Rejected::Blocked,
            Some(INVALID_FORM_BODY) => form(body),
            _ => Rejected::Other(match body["message"].as_str() {
                Some(message) => format!("Discord refused: {message}"),
                None => format!("Discord answered {status}."),
            }),
        }
    };
    rejected.into()
}

/// What a form Discord refused says: its codes for a wrong login and a new
/// location, else its words field by field.
fn form(body: &Value) -> Rejected {
    fn has(value: &Value, code: &str) -> bool {
        value.as_object().is_some_and(|object| {
            object.iter().any(|(key, value)| match key.as_str() {
                "_errors" => value
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|error| error["code"] == code),
                _ => has(value, code),
            })
        })
    }
    let errors = &body["errors"];
    if has(errors, "INVALID_LOGIN") {
        Rejected::WrongLogin
    } else if has(errors, "ACCOUNT_LOGIN_VERIFICATION_EMAIL") {
        Rejected::CheckEmail
    } else {
        Rejected::Other(
            form_errors(body).unwrap_or_else(|| "Discord refused what was typed.".into()),
        )
    }
}
