//! The discovery document: what an instance says it offers, and the fetch
//! that reads it.

use serde::{Deserialize, Serialize};

use super::*;
use crate::error::Error;

/// Who an instance lets sign in.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Identity {
    /// A user name, or an email address.
    UsernameOrEmail,
    /// A user name only.
    Username,
    /// An email address only.
    Email,
    /// Something this build does not know, which the sign-in form shows as a
    /// user name field and lets the instance refuse.
    #[default]
    #[serde(other)]
    Unknown,
}

/// How an instance registers new accounts.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Registration {
    /// Sign-up is open.
    Open,
    /// Sign-up needs an invite or a registration URL.
    Invite,
    /// Sign-up is closed.
    #[default]
    Closed,
    /// Something this build does not know; treated as closed.
    #[serde(other)]
    Unknown,
}

/// Which CAPTCHA an instance asks for.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Captcha {
    /// None.
    #[default]
    None,
    /// ALTCHA, which Icebreak solves itself.
    Altcha,
    /// A browser challenge this build cannot answer; sign-in stops and says so.
    #[serde(other)]
    Unsupported,
}

/// The age an instance lets sign up, if it asks.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AgePolicy {
    /// Nobody is asked.
    #[default]
    None,
    /// A date of birth is asked for at sign-up.
    Declared,
    /// Something this build does not know; the sign-up form asks for a date.
    #[serde(other)]
    Unknown,
}

/// What an instance says it offers, as opposed to what Icebreak offers.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default)]
pub struct Features {
    /// How new accounts are made there.
    pub registration: Registration,
    /// What a person signs in with.
    pub account_identity: Identity,
    /// Sign-in through the instance's own browser pages.
    pub sso: bool,
    /// Which CAPTCHA, if any, is asked for.
    pub captcha: Captcha,
    /// Whether a date of birth is asked for.
    pub age: AgePolicy,
    /// Whether voice is enabled there.
    pub voice: bool,
    /// Whether GIF search is enabled there.
    pub gifs: bool,
    /// Whether stickers are enabled there.
    pub stickers: bool,
    /// Whether premium is offered there.
    pub premium: bool,
    /// Whether experiments are enabled there.
    pub experiments: bool,
    /// Whether the instance publishes its administration API.
    pub admin: bool,
    /// Notices the instance asks Icebreak to show.
    pub notices: Vec<Notice>,
}

/// A notice an instance asks to show, verbatim.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct Notice {
    /// The notice itself.
    #[serde(default)]
    pub message: String,
    /// Where it links, if anywhere.
    #[serde(default)]
    pub url: Option<String>,
}

impl Features {
    /// Whether Icebreak can create an account on this instance at all.
    #[must_use]
    pub const fn can_register(&self) -> bool {
        !matches!(
            self.registration,
            Registration::Closed | Registration::Unknown
        ) && !matches!(self.captcha, Captcha::Unsupported)
    }

    /// Whether Icebreak can answer this instance's sign-in challenge itself.
    #[must_use]
    pub const fn captcha_is_solvable(&self) -> bool {
        !matches!(self.captcha, Captcha::Unsupported)
    }
}

/// What an instance will accept, in the units its document gives.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default)]
pub struct Limits {
    /// The longest message body.
    pub message_length: u32,
    /// How many attachments one message may carry.
    pub attachment_count: u32,
    /// The largest one attachment may be, in bytes.
    pub attachment_bytes: u64,
    /// The largest one upload may be, in bytes.
    pub upload_bytes: u64,
    /// The longest user name.
    pub username_length: u32,
    /// The longest nickname.
    pub nickname_length: u32,
    /// How many guilds one account may join.
    pub guild_count: u32,
    /// The longest the instance will ask to be left alone, in milliseconds.
    pub rate_limit_retry_cap_ms: u64,
}

impl Default for Limits {
    /// Conservative defaults, used only until the instance's own arrive: what
    /// neither an unreadable field nor an old instance can make Icebreak exceed.
    fn default() -> Self {
        Self {
            message_length: 2000,
            attachment_count: 10,
            attachment_bytes: 25 * 1024 * 1024,
            upload_bytes: 25 * 1024 * 1024,
            username_length: 32,
            nickname_length: 32,
            guild_count: 100,
            rate_limit_retry_cap_ms: 60_000,
        }
    }
}

/// A discovery document, as the instance published it.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct Document {
    /// The document's own version.
    pub version: u32,
    /// The instance's endpoints.
    pub endpoints: RawEndpoints,
    /// What the instance offers.
    pub features: Features,
    /// What the instance accepts.
    pub limits: Limits,
}

/// What Icebreak keeps of an instance: its origin, its endpoints, what it
/// offers, and what it accepts. Stored per account so a restart needs no
/// discovery round trip.
#[derive(Clone, Debug, PartialEq)]
pub struct Discovered {
    /// The origin the document came from, which the account stays pinned to.
    pub origin: Origin,
    /// The document's version.
    pub version: u32,
    /// The validated endpoints.
    pub endpoints: Endpoints,
    /// What the instance offers.
    pub features: Features,
    /// What the instance accepts.
    pub limits: Limits,
}

impl Discovered {
    /// Reads a discovery body fetched from `origin`.
    pub fn parse(origin: &Origin, body: &[u8], bounds: &Bounds) -> Result<Self, Error> {
        let text = core::str::from_utf8(body)
            .map_err(|_| Error::api("the discovery document is not text"))?;
        if depth(text) > bounds.max_json_depth {
            return Err(Error::api("the discovery document nests too deeply"));
        }
        let document: Document = serde_json::from_str(text)
            .map_err(|err| Error::api(format!("the discovery document is not Fluxer's: {err}")))?;
        let endpoints = document.endpoints.validate(origin)?;
        Ok(Self {
            origin: origin.clone(),
            version: document.version,
            endpoints,
            features: document.features,
            limits: document.limits,
        })
    }
}

/// How deeply a JSON text nests, counted without building it.
fn depth(text: &str) -> usize {
    let mut depth = 0usize;
    let mut deepest = 0usize;
    let mut quoted = false;
    let mut escaped = false;
    for byte in text.bytes() {
        if quoted {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                quoted = false;
            }
            continue;
        }
        match byte {
            b'"' => quoted = true,
            b'{' | b'[' => {
                depth += 1;
                deepest = deepest.max(depth);
            }
            b'}' | b']' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    deepest
}

/// Fetches `origin`'s discovery document, following same-origin redirects only.
///
/// Every hop is checked against `policy` before it is fetched, so a redirect
/// to a private address is refused as firmly as the first request would be.
pub fn discover(
    origin: &Origin,
    transport: &dyn DiscoveryTransport,
    resolver: &dyn Resolver,
    policy: AddressPolicy,
    bounds: &Bounds,
) -> Result<Discovered, Error> {
    origin.check_policy(policy, resolver)?;
    let mut url = origin.discovery_url();
    let origin_scheme = url.scheme().to_owned();
    let mut hops = 0u8;
    loop {
        let fetched = transport.get(&url, bounds)?;
        match fetched.status {
            200..=299 => return Discovered::parse(origin, &fetched.body, bounds),
            300..=399 => {
                let location = fetched
                    .location
                    .ok_or_else(|| Error::api("the discovery redirect names nowhere"))?;
                if hops >= bounds.max_redirects {
                    return Err(Error::api("the discovery document redirects too often"));
                }
                hops += 1;
                let next = url
                    .join(&location)
                    .map_err(|_| Error::api("the discovery redirect is not a URL"))?;
                if next.scheme() != origin_scheme && next.scheme() != "https" {
                    return Err(Error::api("the discovery redirect leaves https"));
                }
                let host = next
                    .host_str()
                    .ok_or_else(|| Error::api("the discovery redirect has no host"))?
                    .to_owned();
                policy.check(&host, resolver)?;
                url = next;
            }
            404 | 410 => {
                return Err(Error::unsupported(format!(
                    "{origin} is not a Fluxer instance: it has no {WELL_KNOWN_PATH}"
                )));
            }
            status => {
                return Err(Error::status(
                    status,
                    format!("{origin} could not describe itself"),
                ));
            }
        }
    }
}
