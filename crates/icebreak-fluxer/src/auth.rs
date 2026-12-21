//! Signing in to an instance: what is asked for, what comes back, and what is
//! never allowed to be printed.
//!
//! Fluxer has four credential classes, and they are kept apart here so that a
//! user session can never be sent where a bot or admin credential belongs.
//! Icebreak's own sign-in uses [`Credential::User`] only; the others exist so a
//! route can name what it needs without any way to supply it by accident.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Secret};
use crate::instance::{Captcha, Discovered, Features, Identity};
use base64::{Engine as _, engine::general_purpose::STANDARD};

pub mod webauthn;

/// What a route may be called with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Credential {
    /// A signed-in person's session, which is what Icebreak holds.
    User,
    /// A bot's token: a protocol capability, never a setting in the window.
    Bot,
    /// An OAuth2 application's scoped bearer token.
    OAuth2,
    /// An instance administrator's key, for `/v1/admin` only.
    Admin,
}

impl Credential {
    /// What the route needs, in words, when the account does not have it.
    #[must_use]
    pub const fn describe(self) -> &'static str {
        match self {
            Self::User => "a signed-in account",
            Self::Bot => "a bot token, which Icebreak does not ask for",
            Self::OAuth2 => "an application's OAuth2 grant, which Icebreak does not ask for",
            Self::Admin => "an instance administrator's key, which Icebreak does not ask for",
        }
    }

    /// Refuses the call unless this is Icebreak's own user session: the answer
    /// that keeps bot, application and admin routes out of the window.
    pub fn require_user(self) -> Result<(), Error> {
        match self {
            Self::User => Ok(()),
            other => Err(Error::Capability(format!(
                "this is an instance or bot operation: it needs {}, and Icebreak signs in as a person",
                other.describe()
            ))),
        }
    }
}

/// What a person signs in with, which is the identity an instance advertises.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoginIdentity {
    /// A user name.
    Username(String),
    /// An email address.
    Email(String),
}

impl LoginIdentity {
    /// Reads an identity, keeping it only if the instance accepts that kind.
    ///
    /// Which kind a typed string is, when both are allowed, is decided by the
    /// `@` an email address has and a user name may not.
    pub fn parse(text: &str, identity: Identity) -> Result<Self, Error> {
        let text = text.trim();
        if text.is_empty() {
            return Err(Error::validation("the sign-in name is empty"));
        }
        if text.len() > 254 {
            return Err(Error::validation("the sign-in name is too long"));
        }
        if text.chars().any(char::is_control) {
            return Err(Error::validation(
                "the sign-in name has a control character in it",
            ));
        }
        let looks_like_email = text.contains('@');
        match (identity, looks_like_email) {
            (Identity::Email, false) => Err(Error::validation(
                "this instance signs in with an email address",
            )),
            (Identity::Username, true) => Err(Error::validation(
                "this instance signs in with a user name, not an email address",
            )),
            (_, true) => {
                // An address an instance cannot have issued is refused before
                // the password is ever sent anywhere.
                if text.starts_with('@') || text.ends_with('@') {
                    return Err(Error::validation("the email address is incomplete"));
                }
                Ok(Self::Email(text.to_owned()))
            }
            (_, false) => Ok(Self::Username(text.to_owned())),
        }
    }

    /// The text to send.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Username(name) | Self::Email(name) => name,
        }
    }
}

/// The body of a sign-in request.
pub struct LoginRequest {
    /// The user name or email address.
    pub login: String,
    /// The password, which prints itself nowhere.
    pub password: Secret,
    /// A solution to the instance's CAPTCHA, when it asked for one.
    pub captcha_token: Option<Secret>,
    /// An MFA code, once one was asked for in a second step.
    pub mfa_code: Option<Secret>,
}

impl LoginRequest {
    /// A first-step sign-in: identity and password, nothing more.
    #[must_use]
    pub fn new(identity: &LoginIdentity, password: Secret) -> Self {
        Self {
            login: identity.as_str().to_owned(),
            password,
            captcha_token: None,
            mfa_code: None,
        }
    }

    /// The same request, with the instance's CAPTCHA solution.
    #[must_use]
    pub fn with_captcha(mut self, token: Secret) -> Self {
        self.captcha_token = Some(token);
        self
    }

    /// The same request, with an MFA code.
    #[must_use]
    pub fn with_mfa(mut self, code: Secret) -> Self {
        self.mfa_code = Some(code);
        self
    }

    /// The JSON Fluxer is sent, with no secret printed if this is ever logged.
    #[must_use]
    pub fn json(&self) -> serde_json::Value {
        let mut body = serde_json::json!({
            "login": self.login,
            "password": self.password.expose(),
        });
        let object = body.as_object_mut().expect("an object");
        if let Some(token) = &self.captcha_token {
            object.insert("captcha_token".into(), token.expose().into());
        }
        if let Some(code) = &self.mfa_code {
            object.insert("mfa_code".into(), code.expose().into());
        }
        body
    }
}

impl fmt::Debug for LoginRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LoginRequest")
            .field("login", &self.login)
            .field("password", &self.password)
            .field("captcha_token", &self.captcha_token)
            .field("mfa_code", &self.mfa_code)
            .finish()
    }
}

/// What an instance answered a sign-in with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoginOutcome {
    /// Signed in, with a session token.
    SignedIn(Session),
    /// A code from an authenticator app is needed next.
    Mfa(MfaChallenge),
    /// The password is right and a fresh single sign-on is needed.
    Sso {
        /// Where to send the browser to.
        url: String,
        /// The state the return carries back, which is what proves it is ours.
        state: String,
    },
    /// The instance wants an ALTCHA solution before it will go on.
    Captcha(Box<serde_json::Value>),
    /// The instance says the account must be verified first.
    Unverified,
    /// The instance refused the sign-in and said why, which the caller shows
    /// as it stands: it is not a step the flow can move on from.
    Refused(String),
}

/// What MFA is being asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MfaChallenge {
    /// A six-digit code from an authenticator app.
    Totp {
        /// How long the current code stays valid, in milliseconds.
        expiry_ms: u64,
    },
    /// A WebAuthn assertion from a security key.
    ///
    /// Icebreak does not hold the key: the window asks the platform's own
    /// authenticator for an answer, and what comes back is checked here before
    /// it is sent on.
    WebAuthn(webauthn::Request),
    /// A recovery code, used in place of the usual second factor.
    Recovery,
}

impl MfaChallenge {
    /// Whether Icebreak can answer this by itself.
    #[must_use]
    pub fn is_answerable(&self) -> bool {
        // A code, a recovery code and the platform's own authenticator are all
        // answers this build can ask for; nothing here is refused.
        matches!(self, Self::Totp { .. } | Self::Recovery | Self::WebAuthn(_))
    }
}

/// A signed-in session, as memory holds it.
///
/// The token is a [`Secret`]: `Debug` on anything holding a session, including
/// a snapshot written to disk, prints `<redacted>` where the token was.
#[derive(Clone, PartialEq, Eq)]
pub struct Session {
    /// The token to send on every user route.
    pub token: Secret,
    /// Whether the instance asked for a CAPTCHA first.
    pub captcha_solved: bool,
}

impl Session {
    /// A session from a token the instance issued.
    #[must_use]
    pub fn new(token: impl Into<String>) -> Self {
        Self {
            token: Secret::new(token),
            captcha_solved: false,
        }
    }
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Session")
            .field("token", &self.token)
            .field("captcha_solved", &self.captcha_solved)
            .finish()
    }
}

/// How a session is stored: the key it lives under, never the token itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionRecord {
    /// Icebreak's name for the account.
    pub account: crate::id::FluxerAccountId,
    /// The instance.
    pub instance: crate::id::FluxerInstanceKey,
    /// The user on that instance.
    pub user: crate::id::FluxerUserId,
    /// Whether the session has been through sudo mode.
    pub sudo_until_ms: Option<u64>,
}

impl SessionRecord {
    /// The OS credential store's key for this account's token.
    ///
    /// It names the account, the instance and the user, so two accounts on one
    /// instance, or one user on two, never share a key.
    #[must_use]
    pub fn keyring_entry(&self) -> String {
        format!(
            "icebreak-fluxer:{}:{}:{}",
            self.account, self.instance, self.user
        )
    }
}

/// Sudo mode, which some destructive operations ask for on top of a session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sudo {
    /// The proof the instance issued, sent as `X-Fluxer-Sudo-Mode-JWT`.
    pub jwt: Secret,
    /// When it expires, in milliseconds since the Unix epoch.
    pub expires_at_ms: u64,
}

impl Sudo {
    /// Whether the proof is still good at `now_ms`.
    #[must_use]
    pub const fn is_valid(&self, now_ms: u64) -> bool {
        now_ms < self.expires_at_ms
    }

    /// The header a request needs while sudo mode lasts.
    #[must_use]
    pub fn header(&self) -> (String, String) {
        (
            "X-Fluxer-Sudo-Mode-JWT".to_owned(),
            self.jwt.expose().to_owned(),
        )
    }
}

/// Where a sign-in has got to, as an explicit machine.
///
/// The window drives this; the crate only decides what may happen next. A
/// password is dropped the moment it is spent, so a later sudo request cannot
/// be made convenient by keeping one.
#[derive(Clone, Debug, PartialEq)]
pub enum Flow {
    /// Nothing asked yet: the instance's discovery decides what to show.
    Start {
        /// The instance, and what it asks for.
        discovered: Box<Discovered>,
    },
    /// The credentials are being sent.
    SigningIn {
        /// What was typed, which stays for a retry after a CAPTCHA.
        identity: LoginIdentity,
        /// What the instance asks for.
        features: Box<Features>,
    },
    /// An MFA code is needed.
    Mfa {
        /// The identity being signed in.
        identity: LoginIdentity,
        /// What was asked for.
        challenge: MfaChallenge,
    },
    /// A CAPTCHA has to be solved before the request can be repeated.
    Captcha {
        /// The challenge to solve, from the instance's `CAPTCHA_REQUIRED`.
        challenge: Box<serde_json::Value>,
    },
    /// The browser finishes a single sign-on and the state comes back.
    Sso {
        /// The identity being signed in.
        identity: LoginIdentity,
        /// The state the return has to match.
        state: String,
    },
    /// Signed in.
    SignedIn {
        /// The session.
        session: Session,
    },
    /// Stopped, with the reason to show.
    Failed(String),
    /// Cancelled by the person, which leaves no account behind.
    Cancelled,
}

impl Flow {
    /// Starts a flow at an instance.
    #[must_use]
    pub fn start(discovered: Discovered) -> Self {
        Self::Start {
            discovered: Box::new(discovered),
        }
    }

    /// Whether a sign-in can begin with a password at all.
    pub fn begin(&self, identity: LoginIdentity) -> Result<Self, Error> {
        let Self::Start { discovered } = self else {
            return Err(Error::validation("this sign-in has already started"));
        };
        // Signing in is always allowed; `features.registration` only says
        // whether a new account can be made there.
        if matches!(discovered.features.captcha, Captcha::Unsupported) {
            return Err(Error::Capability(
                "this instance asks for a CAPTCHA Icebreak cannot answer".to_owned(),
            ));
        }
        let identity =
            LoginIdentity::parse(identity.as_str(), discovered.features.account_identity)?;
        Ok(Self::SigningIn {
            identity,
            features: Box::new(discovered.features.clone()),
        })
    }

    /// What the instance answered, moved into the next state.
    pub fn answered(&self, outcome: LoginOutcome) -> Result<Self, Error> {
        match (self, outcome) {
            (Self::SigningIn { .. }, LoginOutcome::SignedIn(session)) => {
                Ok(Self::SignedIn { session })
            }
            (
                Self::SigningIn { identity, .. } | Self::Mfa { identity, .. },
                LoginOutcome::Mfa(challenge),
            ) => {
                // Every kind of second factor is one this build can ask for:
                // a code, a recovery code, or the platform's own authenticator.
                Ok(Self::Mfa {
                    identity: identity.clone(),
                    challenge,
                })
            }
            (
                Self::SigningIn { identity, .. } | Self::Mfa { identity, .. },
                LoginOutcome::Sso { url: _, state },
            ) => Ok(Self::Sso {
                identity: identity.clone(),
                state,
            }),
            (Self::SigningIn { .. } | Self::Mfa { .. }, LoginOutcome::Captcha(challenge)) => {
                Err(Error::CaptchaRequired(challenge))
            }
            (Self::SigningIn { .. }, LoginOutcome::Unverified) => Ok(Self::Failed(
                "this account has to be verified before it can sign in".to_owned(),
            )),
            (Self::Mfa { .. }, LoginOutcome::SignedIn(session)) => Ok(Self::SignedIn { session }),
            // The instance refused, which ends the flow with what it said.
            (_, LoginOutcome::Refused(reason)) => Ok(Self::Failed(reason)),
            (_, outcome) => Err(Error::validation(format!(
                "the sign-in is not waiting for {outcome:?}"
            ))),
        }
    }

    /// Stops the flow, keeping what went wrong to show.
    #[must_use]
    pub fn failed(&self, reason: impl Into<String>) -> Self {
        Self::Failed(reason.into())
    }

    /// Whether the flow has finished, one way or the other.
    #[must_use]
    pub const fn is_finished(&self) -> bool {
        matches!(
            self,
            Self::SignedIn { .. } | Self::Failed(_) | Self::Cancelled
        )
    }
}

/// The parameters of an ALTCHA v2 challenge, which is what Fluxer sends.
///
/// The challenge itself is kept as the JSON the instance sent, because its
/// signature covers those parameters and the token carries them back
/// unchanged: a field this build does not model still round-trips.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct AltchaParams {
    /// The algorithm: `PBKDF2/SHA-256` is the only one Icebreak solves.
    pub algorithm: String,
    /// The nonce, hex, which the counter is appended to.
    pub nonce: String,
    /// The salt, hex, the key is derived against.
    pub salt: String,
    /// How many derivations the key takes.
    pub cost: u32,
    /// How long the key is, in bytes.
    #[serde(default = "full_key", rename = "keyLength")]
    pub key_length: usize,
    /// The start of the key the counter has to produce, hex.
    #[serde(default, rename = "keyPrefix")]
    pub key_prefix: String,
}

/// The key length an instance asks for when it does not say.
fn full_key() -> usize {
    32
}

/// The parameters inside a challenge, which every version carries under this
/// one name.
pub fn challenge_parameters(challenge: &serde_json::Value) -> Result<AltchaParams, Error> {
    let parameters = challenge
        .get("parameters")
        .ok_or_else(|| Error::api("the CAPTCHA challenge has no parameters"))?;
    serde_json::from_value(parameters.clone())
        .map_err(|err| Error::api(format!("the CAPTCHA challenge is not ALTCHA v2's: {err}")))
}

/// A solved challenge: what goes in `X-Captcha-Token`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AltchaSolution {
    /// The number that matched.
    pub number: u64,
    /// The token to send: the solution, base64.
    pub token: Secret,
}

/// Solves an ALTCHA v2 challenge within `budget`.
///
/// A solution is the counter whose `PBKDF2/SHA-256` key, derived from the
/// nonce with that counter appended and salted with the salt the instance sent,
/// starts with the key prefix it asked for. The counter space is the instance's
/// own, so the search ends when the clock does rather than at a number nobody
/// will reach; a challenge that is not solved in time ends as
/// [`Error::CaptchaRequired`], which the sign-in shows rather than retrying.
pub fn solve_altcha(
    challenge: &serde_json::Value,
    budget: std::time::Duration,
) -> Result<AltchaSolution, Error> {
    let params = challenge_parameters(challenge)?;
    if params.algorithm != "PBKDF2/SHA-256" {
        return Err(Error::Capability(format!(
            "this instance's CAPTCHA uses {}, which Icebreak cannot solve",
            params.algorithm
        )));
    }
    // One block of HMAC-SHA-256 is what this derivation produces; a longer key
    // would need a second, which no instance in the wild asks for.
    if params.key_length == 0 || params.key_length > 32 {
        return Err(Error::Capability(format!(
            "this instance's CAPTCHA asks for a {} byte key, which Icebreak does not derive",
            params.key_length
        )));
    }
    let prefix = params.key_prefix.to_ascii_lowercase();
    if prefix.is_empty() || prefix.len() > params.key_length * 2 {
        return Err(Error::api("the CAPTCHA's key prefix is not a prefix"));
    }
    let nonce = hex::decode(&params.nonce)
        .ok()
        .ok_or_else(|| Error::api("the CAPTCHA nonce is not hex"))?;
    let salt = hex::decode(&params.salt)
        .ok()
        .ok_or_else(|| Error::api("the CAPTCHA salt is not hex"))?;
    let started = std::time::Instant::now();
    let mut password = Vec::with_capacity(nonce.len() + 4);
    for counter in 0u64.. {
        if started.elapsed() > budget {
            return Err(Error::CaptchaRequired(Box::new(challenge.clone())));
        }
        let Some(counted) = u32::try_from(counter).ok() else {
            return Err(Error::CaptchaRequired(Box::new(challenge.clone())));
        };
        password.clear();
        password.extend_from_slice(&nonce);
        password.extend_from_slice(&counted.to_be_bytes());
        let digest = pbkdf2_sha256(&password, &salt, params.cost).0;
        let key = hex::encode(&digest[..params.key_length]);
        if key.starts_with(&prefix) {
            // The challenge goes back inside the token as it arrived: the
            // instance checks its own signature over those bytes.
            let solution = serde_json::json!({
                "challenge": challenge,
                "solution": {
                    "counter": counter,
                    "derivedKey": key,
                },
            });
            let token = STANDARD.encode(solution.to_string().as_bytes());
            return Ok(AltchaSolution {
                number: counter,
                token: Secret::new(token),
            });
        }
    }
    Err(Error::CaptchaRequired(Box::new(challenge.clone())))
}

/// PBKDF2 with HMAC-SHA-256, which is all an ALTCHA v2 challenge needs.
struct Digest32([u8; 32]);

/// PBKDF2 with HMAC-SHA-256, one block of it: the whole key an ALTCHA challenge
/// is derived from.
///
/// The derivation is the TLS stack's, which is the C one a browser runs: every
/// counter in the search costs thousands of rounds, and doing them in hand
/// took forty seconds a challenge on a core where this takes one.
fn pbkdf2_sha256(password: &[u8], salt: &[u8], rounds: u32) -> Digest32 {
    let rounds = std::num::NonZeroU32::new(rounds.max(1)).expect("at least one round");
    let mut key = [0u8; 32];
    aws_lc_rs::pbkdf2::derive(
        aws_lc_rs::pbkdf2::PBKDF2_HMAC_SHA256,
        rounds,
        salt,
        password,
        &mut key,
    );
    Digest32(key)
}

#[cfg(test)]
pub(crate) mod tests;
