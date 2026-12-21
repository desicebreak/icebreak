//! Talking to a discovered instance: building a request, bounding what comes
//! back, and never letting a secret reach a log.
//!
//! No socket is opened here. [`Transport`] is supplied by the caller, which is
//! what lets the desktop use its own TLS and proxy settings, and lets every
//! test in this crate run without a server.

pub mod rate_limit;

use std::fmt;

use crate::error::{Error, Secret};
use crate::instance::Endpoints;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};

/// How a request is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Method {
    /// Reading, and safe to repeat.
    Get,
    /// Making something new. Repeating it makes a second one.
    Post,
    /// Replacing what is at the path.
    Put,
    /// Changing part of what is at the path.
    Patch,
    /// Removing what is at the path.
    Delete,
}

impl Method {
    /// The method's name on the wire.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Patch => "PATCH",
            Self::Delete => "DELETE",
        }
    }

    /// Whether repeating the request after an ambiguous failure is safe.
    ///
    /// A `POST` is not: the instance may have made the message, and asking
    /// again makes a second one. The rest either change nothing or replace
    /// what they name, so they are.
    #[must_use]
    pub const fn is_idempotent(self) -> bool {
        !matches!(self, Self::Post)
    }
}

/// What a request may cost, and what a response may be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    /// Bytes of response body read before the answer is refused.
    pub max_body_bytes: usize,
    /// Headers kept from a response.
    pub max_headers: usize,
    /// Bytes of response body after decompression.
    pub max_decompressed_bytes: usize,
    /// How long the whole request may take.
    pub timeout_ms: u64,
    /// How long connecting may take.
    pub connect_timeout_ms: u64,
}

impl Default for Bounds {
    fn default() -> Self {
        Self {
            max_body_bytes: 8 * 1024 * 1024,
            max_headers: 64,
            max_decompressed_bytes: 16 * 1024 * 1024,
            timeout_ms: 30_000,
            connect_timeout_ms: 10_000,
        }
    }
}

/// A request, ready to send.
#[derive(Clone, PartialEq, Eq)]
pub struct Request {
    /// What it does.
    pub method: Method,
    /// Where it goes.
    pub url: String,
    /// The headers to send, in order.
    pub headers: Vec<(String, String)>,
    /// The body, if the method carries one.
    pub body: Option<Vec<u8>>,
}

impl fmt::Debug for Request {
    /// Prints the URL with its signature and the headers with their secrets
    /// replaced, so a request can be shown while a signed media URL or a
    /// session token cannot be read out of the log.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Request")
            .field("method", &self.method)
            .field("url", &RedactedUrl(&self.url))
            .field("headers", &RedactedHeaders(&self.headers))
            .field(
                "body",
                &self
                    .body
                    .as_ref()
                    .map(|body| format!("{} bytes", body.len())),
            )
            .finish()
    }
}

/// A header name whose value is never shown again.
fn is_secret_header(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name == "authorization"
        || name == "cookie"
        || name == "set-cookie"
        || name.starts_with("x-fluxer-sudo")
        || name.starts_with("x-captcha")
        || name.starts_with("x-webhook")
        || name.contains("token")
        || name.contains("secret")
}

/// A URL, printed with the parts that carry a capability replaced.
pub struct RedactedUrl<'a>(pub &'a str);

impl fmt::Debug for RedactedUrl<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", redact_url(self.0))
    }
}

impl fmt::Display for RedactedUrl<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", redact_url(self.0))
    }
}

/// A URL with its query string and its userinfo replaced by `<redacted>`.
///
/// Signed media URLs and upload capabilities live in exactly those two places,
/// so neither survives being printed.
#[must_use]
pub fn redact_url(url: &str) -> String {
    let Some((head, tail)) = url.split_once('?') else {
        return redact_userinfo(url);
    };
    let fragment = tail.find('#').map_or("", |at| &tail[at..]);
    let query = if tail.is_empty() {
        String::new()
    } else {
        "<redacted>".to_owned()
    };
    format!("{}?{query}{fragment}", redact_userinfo(head))
}

fn redact_userinfo(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_owned();
    };
    match rest.find('@') {
        Some(at) if !rest[..at].contains('/') => {
            format!("{scheme}://<redacted>@{}", &rest[at + 1..])
        }
        _ => url.to_owned(),
    }
}

/// Headers, printed with the values that are credentials replaced.
pub struct RedactedHeaders<'a>(pub &'a [(String, String)]);

impl fmt::Debug for RedactedHeaders<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut map = f.debug_map();
        for (name, value) in self.0 {
            if is_secret_header(name) {
                map.entry(&name.as_str(), &"<redacted>");
            } else {
                map.entry(&name.as_str(), &value.as_str());
            }
        }
        map.finish()
    }
}

/// A response, as a transport read it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    /// The status.
    pub status: u16,
    /// The headers, already bounded.
    pub headers: Vec<(String, String)>,
    /// The body, already decompressed and already bounded.
    pub body: Vec<u8>,
}

impl Response {
    /// The value of `name`, if the instance sent it, ignoring case.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(header, _)| header.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// The body as JSON, refusing an answer that is not what was asked for.
    pub fn json(&self) -> Result<serde_json::Value, Error> {
        serde_json::from_slice(&self.body).map_err(|err| {
            Error::api(format!(
                "Fluxer's answer was not JSON ({err}), and started with {:?}",
                String::from_utf8_lossy(&self.body[..self.body.len().min(64)])
            ))
        })
    }

    /// The error a non-2xx answer stands for, with Fluxer's `code` and
    /// `message` read out of it when it sent them.
    pub fn error(&self) -> Error {
        let mut code = None;
        let mut message = None;
        if let Ok(json) = serde_json::from_slice::<serde_json::Value>(&self.body) {
            code = json
                .get("code")
                .and_then(|code| code.as_str().or_else(|| code.as_u64().map(|_| "?")))
                .map(str::to_owned);
            message = json
                .get("message")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned);
            // A form body names the field that was wrong and says why, which is
            // the sentence a person can act on: "Invalid username or password",
            // not "Invalid form body".
            if let Some(said) = json
                .get("errors")
                .and_then(serde_json::Value::as_array)
                .into_iter()
                .flatten()
                .find_map(|error| error.get("message").and_then(serde_json::Value::as_str))
            {
                message = Some(said.to_owned());
            }
        }
        let described = match (code.as_deref(), message) {
            (Some(code), Some(message)) => format!("{code}: {message}"),
            (Some(code), None) => code.to_owned(),
            (None, Some(message)) => message,
            (None, None) => match self.status {
                401 | 403 => "the instance refused the session".to_owned(),
                _ => "no reason was given".to_owned(),
            },
        };
        // A challenge is not a refusal: the same request goes again with the
        // solution, so the challenge itself leaves here rather than a status
        // nobody can act on.
        if matches!(
            code.as_deref(),
            Some("CAPTCHA_REQUIRED" | "INVALID_CAPTCHA" | "CAPTCHA_INVALID")
        ) && let Ok(json) = serde_json::from_slice::<serde_json::Value>(&self.body)
            && let Some(challenge) = json.get("altcha_challenge")
        {
            return Error::CaptchaRequired(Box::new(challenge.clone()));
        }
        match self.status {
            401 => Error::AuthExpired,
            403 => Error::Capability(described),
            404 | 410 => Error::status(self.status, described),
            409 => Error::api(described),
            429 => Error::RateLimited {
                retry_after_ms: self.retry_after_ms(),
                global: self
                    .header("x-ratelimit-global")
                    .is_some_and(|value| value.eq_ignore_ascii_case("true")),
            },
            status if status >= 500 => Error::transport(format!(
                "Fluxer answered {status} ({described}); trying again later may work"
            )),
            status => Error::status(status, described),
        }
    }

    /// How long the instance asked to be left alone, preferring the body's
    /// milliseconds over the rounded `Retry-After` seconds.
    #[must_use]
    pub fn retry_after_ms(&self) -> u64 {
        if let Ok(json) = serde_json::from_slice::<serde_json::Value>(&self.body) {
            if let Some(seconds) = json.get("retry_after").and_then(serde_json::Value::as_f64) {
                return (seconds.max(0.0) * 1000.0) as u64;
            }
            if let Some(millis) = json
                .get("retry_after_ms")
                .and_then(serde_json::Value::as_u64)
            {
                return millis;
            }
        }
        self.header("retry-after")
            .and_then(|value| value.trim().parse::<u64>().ok())
            .map_or(0, |seconds| seconds.saturating_mul(1000))
    }

    /// The route's bucket, from the headers Fluxer sends beside a limit.
    #[must_use]
    pub fn bucket(&self) -> Option<rate_limit::Limit> {
        let remaining = self.header("x-ratelimit-remaining")?.trim().parse().ok()?;
        let reset_ms = self
            .header("x-ratelimit-reset-after")
            .and_then(|value| value.trim().parse::<f64>().ok())
            .map_or(0, |seconds| (seconds.max(0.0) * 1000.0) as u64);
        Some(rate_limit::Limit {
            remaining,
            reset_in_ms: reset_ms,
            limit: self
                .header("x-ratelimit-limit")
                .and_then(|value| value.trim().parse().ok()),
        })
    }
}

/// How a request reaches the network.
pub trait Transport: Send + Sync {
    /// Sends `request` and reads the answer within `bounds`.
    ///
    /// A transport that reads a body larger than `bounds.max_body_bytes`, or
    /// one that decompresses to more than `bounds.max_decompressed_bytes`, must
    /// stop and fail rather than return it.
    fn execute(&self, request: &Request, bounds: &Bounds) -> Result<Response, Error>;
}

/// What every request from one account carries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    /// The token, sent as the `Authorization` header.
    pub token: Secret,
    /// The language the window runs in, sent as `Accept-Language`.
    pub language: String,
    /// Icebreak's own user agent, which names the build and the network.
    pub user_agent: String,
}

impl Session {
    /// A session's headers, in the order the instance sees them.
    #[must_use]
    pub fn headers(&self) -> Vec<(String, String)> {
        let mut headers = vec![
            ("Authorization".to_owned(), self.token.expose().to_owned()),
            ("User-Agent".to_owned(), self.user_agent.clone()),
            ("Accept".to_owned(), "application/json".to_owned()),
            ("Accept-Language".to_owned(), self.language.clone()),
        ];
        if !self.language.is_empty() {
            // The bare language as well, so an instance that ignores the
            // region still gets one it knows.
            if let Some((primary, _)) = self.language.split_once('-') {
                headers.push((
                    "Accept-Language".to_owned(),
                    format!("{primary};q=0.9, {}", self.language),
                ));
                headers.retain(|(name, value)| {
                    !(name == "Accept-Language" && value == &self.language)
                });
            }
        }
        headers
    }
}

/// Builds a request to `path` on an instance.
pub struct RequestBuilder<'a> {
    base: Base<'a>,
    method: Method,
    path: String,
    query: Vec<(String, String)>,
    headers: Vec<(String, String)>,
    body: Option<Vec<u8>>,
}

/// Where a request goes: an instance's API, which is what almost every call
/// uses, or one of its other discovered endpoints.
enum Base<'a> {
    /// The API, with `/v1` added unless the published base already has it.
    Api(&'a Endpoints),
    /// A base that is used as it is: media, static assets, the instance's own
    /// pages, the upload relay.
    Fixed(url::Url),
}

impl<'a> RequestBuilder<'a> {
    /// A request to `path` on the instance's API.
    ///
    /// A segment that carries a user-supplied value, such as a search term, is
    /// percent-encoded; a snowflake is already digits and passes through.
    pub fn new(endpoints: &'a Endpoints, method: Method, path: &[&str]) -> Self {
        Self {
            base: Base::Api(endpoints),
            method,
            path: join(path),
            query: Vec::new(),
            headers: Vec::new(),
            body: None,
        }
    }

    /// A request to `path` on `base`, which is a discovered endpoint such as
    /// the media or static one.
    pub fn on(base: url::Url, method: Method, path: &[&str]) -> Self {
        Self {
            base: Base::Fixed(base),
            method,
            path: join(path),
            query: Vec::new(),
            headers: Vec::new(),
            body: None,
        }
    }

    /// Adds a query parameter, encoded by the URL library.
    #[must_use]
    pub fn query(mut self, name: &str, value: impl ToString) -> Self {
        self.query.push((name.to_owned(), value.to_string()));
        self
    }

    /// Adds a header.
    #[must_use]
    pub fn header(mut self, name: &str, value: impl Into<String>) -> Self {
        self.headers.push((name.to_owned(), value.into()));
        self
    }

    /// Sends `body` as JSON.
    pub fn json(mut self, body: &serde_json::Value) -> Result<Self, Error> {
        self.body = Some(
            serde_json::to_vec(body)
                .map_err(|err| Error::validation(format!("this cannot be sent as JSON: {err}")))?,
        );
        self.headers
            .push(("Content-Type".to_owned(), "application/json".to_owned()));
        Ok(self)
    }

    /// The finished request.
    pub fn build(self) -> Result<Request, Error> {
        let mut url = match &self.base {
            Base::Api(endpoints) => endpoints.api_url(&self.path)?,
            Base::Fixed(base) => {
                let trimmed = base.as_str().trim_end_matches('/');
                url::Url::parse(&format!("{trimmed}/{}", self.path)).map_err(|err| {
                    Error::validation(format!("not a path on that endpoint: {err}"))
                })?
            }
        };
        if !self.query.is_empty() {
            let mut pairs = url.query_pairs_mut();
            for (name, value) in &self.query {
                pairs.append_pair(name, value);
            }
        }
        let mut headers = self.headers;
        if self.body.is_some() && !headers.iter().any(|(name, _)| name == "Content-Type") {
            headers.push(("Content-Type".to_owned(), "application/json".to_owned()));
        }
        Ok(Request {
            method: self.method,
            url: url.to_string(),
            headers,
            body: self.body,
        })
    }
}

/// Encodes each segment and joins them, leaving out an empty one so a route
/// with no path below its base is the base itself.
fn join(path: &[&str]) -> String {
    path.iter()
        .filter(|segment| !segment.is_empty())
        .map(|segment| encode_segment(segment))
        .collect::<Vec<_>>()
        .join("/")
}

/// Percent-encodes one path segment.
///
/// Everything but an RFC 3986 path character is escaped, so a segment that
/// carries a user's search term, an emoji name or a channel id cannot end the
/// path it is in, climb out of it, or add a query of its own.
#[must_use]
pub fn encode_segment(segment: &str) -> String {
    utf8_percent_encode(segment, SEGMENT).to_string()
}

/// Everything but RFC 3986's `pchar`: unreserved, sub-delimiters, colon and
/// at-sign. `@me` is part of several documented paths, so an at-sign is a path
/// character and not something to escape.
const SEGMENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~')
    .remove(b'!')
    .remove(b'$')
    .remove(b'&')
    .remove(b'\'')
    .remove(b'(')
    .remove(b')')
    .remove(b'*')
    .remove(b'+')
    .remove(b',')
    .remove(b';')
    .remove(b'=')
    .remove(b':')
    .remove(b'@');

#[cfg(test)]
mod tests;
