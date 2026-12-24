//! Making a call: one operation, through the account's own session, its own
//! limits and the caller's transport, with paging that never applies a page
//! twice.
//!
//! Nothing here sleeps. A bucket that is over its limit comes back as
//! [`Error::RateLimited`] with how long to wait, and the account actor — which
//! has the clock and the cancellation token — waits
//! [`crate::http::rate_limit::wait`] and calls again. That keeps this module a
//! pure function of (request, limits, transport), which is what lets the
//! conformance tests drive it against the fake with no scheduler.

use std::time::Instant;

use serde_json::Value;

use crate::api::catalog::Operation;
use crate::error::Error;
use crate::http::rate_limit::{Bucket, Limiter};
use crate::http::{Bounds, Method, Request, Response, Session, Transport};
use crate::instance::Endpoints;

/// How much of a paged list to ask for, and where to start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    /// The most to ask for in one answer.
    pub limit: u32,
    /// Where the page starts; the first page starts nowhere.
    pub cursor: Option<Cursor>,
}

/// Where a page starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cursor {
    /// The items before this id.
    Before(String),
    /// The items after this id.
    After(String),
    /// The items around this id.
    Around(String),
    /// The items after a cursor the instance returned.
    Cursor(String),
    /// The items at this offset.
    Offset(u64),
}

impl Cursor {
    /// The query parameter it becomes.
    #[must_use]
    pub fn pair(&self) -> (&'static str, String) {
        match self {
            Self::Before(id) => ("before", id.clone()),
            Self::After(id) => ("after", id.clone()),
            Self::Around(id) => ("around", id.clone()),
            Self::Cursor(cursor) => ("after", cursor.clone()),
            Self::Offset(offset) => ("offset", offset.to_string()),
        }
    }
}

impl Page {
    /// The first page of a list.
    #[must_use]
    pub const fn first(limit: u32) -> Self {
        Self {
            limit,
            cursor: None,
        }
    }
}

/// One account's way of calling its instance.
pub struct Client<'a> {
    /// The account's token and headers.
    pub session: &'a Session,
    /// The account's own rate limits, which no other account shares.
    pub limiter: &'a mut Limiter,
    /// How a request reaches the network.
    pub transport: &'a dyn Transport,
    /// The instance's discovered endpoints.
    pub endpoints: &'a Endpoints,
    /// What a response may cost.
    pub bounds: Bounds,
}

/// A request that has been decorated and checked against the account's rate
/// limiter, waiting for transport execution and header observation.
pub(crate) struct PreparedCall {
    pub(crate) request: Request,
    bucket: Bucket,
    method: Method,
}

impl Client<'_> {
    /// Makes one call, with no query and no body.
    pub fn call(&mut self, operation: &Operation, segments: &[&str]) -> Result<Value, Error> {
        self.call_with(operation, segments, &[], None)
    }

    /// Makes one call with query parameters and, when `body` is given, a JSON
    /// body.
    ///
    /// A bucket that is over its limit is refused before anything is sent, so
    /// the caller waits rather than the instance refusing.
    pub fn call_with(
        &mut self,
        operation: &Operation,
        segments: &[&str],
        query: &[(&str, String)],
        body: Option<&Value>,
    ) -> Result<Value, Error> {
        self.send(operation, segments, query, body, None)
    }

    /// The same call, carrying one header of its own, which is what a solved
    /// CAPTCHA travels in.
    pub fn call_with_header(
        &mut self,
        operation: &Operation,
        segments: &[&str],
        query: &[(&str, String)],
        body: Option<&Value>,
        header: (&str, &str),
    ) -> Result<Value, Error> {
        self.send(operation, segments, query, body, Some(header))
    }

    pub(crate) fn prepare(
        &self,
        operation: &Operation,
        segments: &[&str],
        query: &[(&str, String)],
        body: Option<&Value>,
        extra: Option<(&str, &str)>,
    ) -> Result<PreparedCall, Error> {
        let request = operation.request(self.endpoints, segments)?;
        let request = decorate(request, self.session, query, body, extra)?;
        let bucket = Bucket::new(operation.template, major_of(&request));
        self.limiter.check(&bucket, Instant::now())?;
        Ok(PreparedCall {
            request,
            bucket,
            method: operation.method,
        })
    }

    pub(crate) fn finish(
        &mut self,
        prepared: &PreparedCall,
        response: Response,
    ) -> Result<Value, Error> {
        if response.status == 429 {
            let global = response
                .header("x-ratelimit-global")
                .is_some_and(|value| value.eq_ignore_ascii_case("true"));
            self.limiter.observe_rate_limited(
                std::time::Duration::from_millis(response.retry_after_ms()),
                global,
                Instant::now(),
            );
            return Err(response.error());
        }
        if let Some(limit) = response.bucket() {
            self.limiter
                .observe(&prepared.bucket, limit, false, Instant::now());
        }
        read(response, prepared.method)
    }

    fn send(
        &mut self,
        operation: &Operation,
        segments: &[&str],
        query: &[(&str, String)],
        body: Option<&Value>,
        extra: Option<(&str, &str)>,
    ) -> Result<Value, Error> {
        let prepared = self.prepare(operation, segments, query, body, extra)?;
        let response = self.transport.execute(&prepared.request, &self.bounds)?;
        self.finish(&prepared, response)
    }

    /// A paged list whose own parameters are on the query string.
    ///
    /// A search names its term in the query rather than the path, so this is
    /// [`Self::paged`] with the call's own parameters beside the page's.
    pub fn search(
        &mut self,
        operation: &Operation,
        segments: &[&str],
        query: &[(&str, &str)],
        page: &Page,
    ) -> Result<Vec<Value>, Error> {
        let mut params: Vec<(&str, String)> = query
            .iter()
            .map(|(name, value)| (*name, (*value).to_owned()))
            .collect();
        params.push(("limit", page.limit.to_string()));
        if let Some(at) = &page.cursor {
            let (name, value) = at.pair();
            params.push((name, value));
        }
        let body = self.call_with(operation, segments, &params, None)?;
        as_list(body)
    }

    /// A paged list, followed for at most `pages` pages, with each id once.
    ///
    /// Fluxer's paging repeats the item a cursor names: the item `after` a
    /// cursor comes back again on the next call. The list here has every id
    /// once, in the order the pages gave them, which is what makes a list
    /// restored from paging agree with one built live from dispatches. A page
    /// that brings nothing new ends the walk, whatever the instance says about
    /// there being more.
    pub fn paged(
        &mut self,
        operation: &Operation,
        segments: &[&str],
        page: &Page,
        pages: usize,
    ) -> Result<Vec<Value>, Error> {
        let mut seen = std::collections::HashSet::new();
        let mut items = Vec::new();
        let mut cursor = page.cursor.clone();
        // Which end of a page names the next one: a list read backwards pages
        // before its oldest item, one read forwards pages after it.
        let backwards = matches!(
            cursor,
            Some(Cursor::Before(_)) | Some(Cursor::Around(_)) | None
        );
        for _ in 0..pages.max(1) {
            let mut query = vec![("limit", page.limit.to_string())];
            if let Some(at) = &cursor {
                let (name, value) = at.pair();
                query.push((name, value));
            }
            let body = self.call_with(operation, segments, &query, None)?;
            let batch = as_list(body)?;
            if batch.is_empty() {
                break;
            }
            // A page shorter than asked for is the last.
            let last = batch.len() < page.limit as usize;
            let mut fresh = 0;
            let mut boundary = None;
            for item in batch {
                // A member names itself by its user's id.
                let id = item
                    .get("id")
                    .or_else(|| item.get("user").and_then(|user| user.get("id")))
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                boundary.clone_from(&id);
                if let Some(id) = &id
                    && !seen.insert(id.clone())
                {
                    continue;
                }
                fresh += 1;
                items.push(item);
            }
            if fresh == 0 || last {
                break;
            }
            cursor = match &cursor {
                Some(Cursor::Offset(offset)) => {
                    Some(Cursor::Offset(offset + u64::from(page.limit)))
                }
                _ => boundary.map(|id| {
                    if backwards {
                        Cursor::Before(id)
                    } else {
                        Cursor::After(id)
                    }
                }),
            };
            if cursor.is_none() {
                break;
            }
        }
        Ok(items)
    }
}

/// The items of a page, whether the instance sent a bare list or one under a
/// name.
fn as_list(body: Value) -> Result<Vec<Value>, Error> {
    match body {
        Value::Array(items) => Ok(items),
        Value::Object(object) => Ok(object
            .get("items")
            .or_else(|| object.get("messages"))
            .or_else(|| object.get("members"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()),
        Value::Null => Ok(Vec::new()),
        other => Err(Error::api(format!(
            "a page was a {}, not a list",
            kind_of(&other)
        ))),
    }
}

fn decorate(
    request: Request,
    session: &Session,
    query: &[(&str, String)],
    body: Option<&Value>,
    extra: Option<(&str, &str)>,
) -> Result<Request, Error> {
    let mut url = url::Url::parse(&request.url)
        .map_err(|err| Error::validation(format!("not a URL: {err}")))?;
    if !query.is_empty() {
        let mut pairs = url.query_pairs_mut();
        for (name, value) in query {
            pairs.append_pair(name, value);
        }
    }
    let mut headers = request.headers;
    headers.extend(session.headers());
    if let Some((name, value)) = extra {
        headers.push((name.to_owned(), value.to_owned()));
    }
    let body =
        match body {
            None => request.body,
            Some(body) => {
                if !headers.iter().any(|(name, _)| name == "Content-Type") {
                    headers.push(("Content-Type".to_owned(), "application/json".to_owned()));
                }
                Some(serde_json::to_vec(body).map_err(|err| {
                    Error::validation(format!("this cannot be sent as JSON: {err}"))
                })?)
            }
        };
    Ok(Request {
        method: request.method,
        url: url.to_string(),
        headers,
        body,
    })
}

fn read(response: Response, method: Method) -> Result<Value, Error> {
    if !(200..300).contains(&response.status) {
        return Err(response.error());
    }
    if response.body.is_empty() {
        return Ok(Value::Null);
    }
    match response.json() {
        Ok(json) => Ok(json),
        // A call whose answer nobody needs, answered with something that is not
        // JSON, is still a call that worked.
        Err(error) if matches!(method, Method::Delete) => {
            let _ = error;
            Ok(Value::Null)
        }
        Err(error) => Err(error),
    }
}

fn kind_of(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "list",
        Value::Object(_) => "object",
    }
}

/// The major resource a request hangs off: the id after its route's first
/// segment, which is what Fluxer keys a bucket by.
fn major_of(request: &Request) -> Option<&str> {
    let path = request.url.split("://").nth(1)?.split('/').nth(2)?;
    if path.is_empty() { None } else { Some(path) }
}

#[cfg(test)]
mod tests;
