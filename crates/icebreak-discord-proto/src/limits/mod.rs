//! Discord's HTTP rate limits, which its API asks every client to keep. Each
//! route belongs to a bucket, named in `X-RateLimit-Bucket`, that allows
//! `X-RateLimit-Remaining` more requests until `X-RateLimit-Reset-After`
//! seconds pass, and a 429 marked global pauses every route. Routes about
//! different channels, servers or webhooks share a bucket's name but not its
//! count. Icebreak waits rather than sending a request Discord would refuse:
//! refusals count against the account, and too many of them get its address
//! blocked for a while.

use std::{
    collections::{HashMap, VecDeque},
    sync::Mutex,
    time::{Duration, Instant},
};

use reqwest::{Method, StatusCode, header::HeaderMap};

use serde_json::Value;

/// Who requests are made for, when it isn't the person: a plugin. Each
/// request it makes tells `tell` how it met the limits, which is how the
/// plugin's page and a warning know a plugin is near Discord's limits.
#[derive(Clone)]
pub struct Asker {
    pub name: std::sync::Arc<str>,
    pub tell: std::sync::Arc<dyn Fn(RateNote) + Send + Sync>,
}

/// How one request made for an [`Asker`] met Discord's limits.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RateNote {
    /// As [`route`] names it.
    pub route: String,
    /// How long Icebreak held it before it went, to stay inside a limit.
    pub held: Duration,
    /// What Discord said is left of the route's bucket, and its size.
    pub remaining: Option<u64>,
    pub limit: Option<u64>,
    /// Discord refused it as too many, asking for this long a wait.
    pub refused: Option<Duration>,
    /// The limit was the account's, across every route.
    pub global: bool,
}

impl RateNote {
    /// The bucket Discord's answer names in its headers.
    pub fn bucket(&mut self, headers: &HeaderMap) {
        let number = |name: &str| {
            headers
                .get(name)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.parse::<u64>().ok())
        };
        self.remaining = number("x-ratelimit-remaining");
        self.limit = number("x-ratelimit-limit");
    }
}

/// The longest Icebreak waits on a limit before giving up on the request.
pub const MAX_WAIT: Duration = Duration::from_secs(60);

/// A time in seconds that Discord sent, held between `min` and `max`: a
/// negative, endless or huge one would panic, and zero would spin.
pub fn sent_seconds(seconds: f64, min: Duration, max: Duration) -> Duration {
    if seconds.is_nan() {
        return min;
    }
    Duration::from_secs_f64(seconds.clamp(min.as_secs_f64(), max.as_secs_f64()))
}

/// Counts what happened within the last `span`, up to `limit` times.
pub struct Window {
    limit: usize,
    span: Duration,
    times: VecDeque<Instant>,
}

impl Window {
    pub const fn new(limit: usize, span: Duration) -> Self {
        Self {
            limit,
            span,
            times: VecDeque::new(),
        }
    }

    /// How long until it may happen again, if it already happened `limit`
    /// times within the span.
    pub fn full(&mut self, now: Instant) -> Option<Duration> {
        while self
            .times
            .front()
            .is_some_and(|&time| now.duration_since(time) >= self.span)
        {
            self.times.pop_front();
        }
        (self.times.len() >= self.limit)
            .then(|| self.span.saturating_sub(now.duration_since(self.times[0])))
    }

    pub fn push(&mut self, now: Instant) {
        if self.full(now).is_some() {
            self.times.pop_front();
        }
        self.times.push_back(now);
    }
}

/// Discord blocks an address for an hour or more once 10,000 of its
/// requests in 10 minutes were refused as unauthorized, forbidden or too
/// many. Icebreak stops asking long before: at a tenth of that, something is
/// going wrong, and after a refused login nothing more can work.
pub struct Refusals {
    inner: Mutex<(Window, bool)>,
}

/// How many refusals in [`REFUSAL_SPAN`] stop Icebreak's requests until fewer
/// are recent.
const REFUSAL_LIMIT: usize = 1000;

const REFUSAL_SPAN: Duration = Duration::from_secs(10 * 60);

impl Default for Refusals {
    fn default() -> Self {
        Self {
            inner: Mutex::new((Window::new(REFUSAL_LIMIT, REFUSAL_SPAN), false)),
        }
    }
}

/// Why Icebreak didn't send a request.
#[derive(Debug, PartialEq, Eq)]
pub enum Stopped {
    /// Discord refused the login.
    Unauthorized,
    /// Too many requests were refused lately; another may go after this.
    Refused(Duration),
}

impl Refusals {
    /// Whether a request may go.
    pub fn check(&self) -> Result<(), Stopped> {
        let mut inner = self.lock();
        if inner.1 {
            return Err(Stopped::Unauthorized);
        }
        match inner.0.full(Instant::now()) {
            Some(wait) => Err(Stopped::Refused(wait)),
            None => Ok(()),
        }
    }

    /// Counts the answer to a request, if Discord refused it.
    pub fn answered(&self, status: StatusCode) {
        if matches!(
            status,
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::TOO_MANY_REQUESTS
        ) {
            self.lock().0.push(Instant::now());
        }
    }

    /// Discord refused the login itself; nothing more goes.
    pub fn unauthorized(&self) {
        self.lock().1 = true;
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, (Window, bool)> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[derive(Default)]
pub struct Limits {
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    /// The bucket each route counts against, as Discord last said: its name
    /// and the route's channel, server or webhook.
    buckets_by_route: HashMap<String, String>,
    buckets: HashMap<String, Bucket>,
    /// Every route waits until then.
    global_until: Option<Instant>,
}

struct Bucket {
    remaining: u64,
    reset: Instant,
}

impl Limits {
    /// Waits until a request on `route` may go, and counts it against its
    /// bucket. Errors when that would take longer than [`MAX_WAIT`].
    pub async fn acquire(&self, route: &str) -> Result<(), Duration> {
        loop {
            let wait = self.reserve(route, Instant::now());
            if wait.is_zero() {
                return Ok(());
            }
            if wait > MAX_WAIT {
                return Err(wait);
            }
            tokio::time::sleep(wait).await;
        }
    }

    /// How long a request on `route` must wait; when it needn't, the request
    /// takes one of its bucket's remaining requests.
    fn reserve(&self, route: &str, now: Instant) -> Duration {
        let mut inner = self.lock();
        if let Some(until) = inner.global_until {
            if until > now {
                return until - now;
            }
            inner.global_until = None;
        }
        let Some(key) = inner.buckets_by_route.get(route).cloned() else {
            return Duration::ZERO;
        };
        let Some(bucket) = inner.buckets.get_mut(&key) else {
            return Duration::ZERO;
        };
        if bucket.reset <= now {
            // The bucket refilled; Discord's next answer says by how much.
            inner.buckets.remove(&key);
            return Duration::ZERO;
        }
        if bucket.remaining == 0 {
            return bucket.reset - now;
        }
        bucket.remaining -= 1;
        Duration::ZERO
    }

    /// Learns the limits from an answer to a request on `route` that
    /// Discord didn't refuse with a 429; see [`Self::limited`] for those.
    pub fn update(&self, route: &str, headers: &HeaderMap) {
        self.update_at(route, StatusCode::OK, headers, &Value::Null, Instant::now());
    }

    /// Learns the limits from a 429 on `route`, with its JSON `body`, whose
    /// `retry_after` and `global` say the same as the headers, or say it
    /// when the headers don't.
    pub fn limited(&self, route: &str, headers: &HeaderMap, body: &Value) {
        let status = StatusCode::TOO_MANY_REQUESTS;
        self.update_at(route, status, headers, body, Instant::now());
    }

    fn update_at(
        &self,
        route: &str,
        status: StatusCode,
        headers: &HeaderMap,
        body: &Value,
        now: Instant,
    ) {
        let text = |name: &str| headers.get(name).and_then(|value| value.to_str().ok());
        let seconds = |value: Option<f64>| {
            value
                .filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
                .map(|seconds| {
                    sent_seconds(seconds, Duration::ZERO, Duration::from_secs(24 * 3600))
                })
        };
        let header_seconds = |name: &str| seconds(text(name).and_then(|value| value.parse().ok()));
        let reset = header_seconds("x-ratelimit-reset-after");
        let remaining = text("x-ratelimit-remaining").and_then(|value| value.parse().ok());
        let mut inner = self.lock();
        let key = match text("x-ratelimit-bucket") {
            Some(name) => format!("{name}{}", major(route)),
            // A route Discord named no bucket for counts on its own.
            None => inner
                .buckets_by_route
                .get(route)
                .cloned()
                .unwrap_or_else(|| route.to_owned()),
        };
        if status != StatusCode::TOO_MANY_REQUESTS {
            if let (Some(remaining), Some(reset)) = (remaining, reset) {
                inner.buckets.insert(
                    key.clone(),
                    Bucket {
                        remaining,
                        reset: now + reset,
                    },
                );
            }
            if text("x-ratelimit-bucket").is_some() {
                inner.buckets_by_route.insert(route.to_owned(), key);
            }
            return;
        }
        // A 429 says how long to wait in its body, more precisely, or its
        // headers; without either, a second.
        let wait = seconds(body["retry_after"].as_f64())
            .or_else(|| header_seconds("retry-after"))
            .into_iter()
            .chain(reset)
            .max()
            .unwrap_or(Duration::from_secs(1));
        let global = body["global"] == true
            || text("x-ratelimit-global") == Some("true")
            || text("x-ratelimit-scope") == Some("global");
        if global {
            inner.global_until = Some(now + wait);
            return;
        }
        inner.buckets.insert(
            key.clone(),
            Bucket {
                remaining: 0,
                reset: now + wait,
            },
        );
        inner.buckets_by_route.insert(route.to_owned(), key);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// The start of a route that Discord counts limits by on their own: its
/// channel, server, or webhook and token. Empty for other routes.
fn major(route: &str) -> &str {
    let path = route.split_once(' ').map_or(route, |(_, path)| path);
    let segments = match path.split('/').find(|segment| !segment.is_empty()) {
        Some("channels" | "guilds") => 2,
        Some("webhooks") => 3,
        _ => return "",
    };
    // The path starts with a slash, so the one after the major segments is
    // that many further on.
    let end = path
        .match_indices('/')
        .nth(segments)
        .map_or(path.len(), |(index, _)| index);
    &path[..end]
}

/// A request's route as Discord counts its limits: the method and path, with
/// the ids in it replaced, except the channel, server or webhook it's about,
/// whose limits are its own. Reactions' emoji are replaced too.
pub fn route(method: &Method, path: &str) -> String {
    let path = path.split_once("/api/v9").map_or(path, |(_, rest)| rest);
    let mut out = format!("{method} ");
    let mut previous = "";
    for (index, segment) in path
        .split('/')
        .filter(|segment| !segment.is_empty())
        .enumerate()
    {
        let major = index == 1 && matches!(previous, "channels" | "guilds" | "webhooks");
        let replaced = if major {
            segment
        } else if previous == "reactions" {
            ":emoji"
        } else if segment.bytes().all(|byte| byte.is_ascii_digit()) {
            ":id"
        } else {
            segment
        };
        out.push('/');
        out.push_str(replaced);
        previous = segment;
    }
    out
}

#[cfg(test)]
mod tests;
