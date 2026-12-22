//! The socket a plugin's request actually opens.
//!
//! The gate decides and resolves; this does what the plan says and nothing else.
//! That is the whole point of the split: the addresses are found once, checked,
//! and then pinned, so a second lookup, the one a DNS-rebinding server is
//! waiting for, can't move the connection somewhere the gate never saw. Every
//! checked address is tried, not just the first, so a name whose first address
//! can't be reached (IPv6 with no working route) still reaches its others.
//!
//! One connection per request, nothing kept between them: no cookie jar, no
//! pool, and no proxy, because a proxy picks the address and the gate already
//! did.

use std::net::SocketAddr;

use anyhow::{Context, Result, anyhow};
use futures_util::StreamExt;
use futures_util::future::BoxFuture;
use futures_util::stream::BoxStream;

use crate::network::{ConnectPlan, Served, Transport};

/// How long a plugin's request may take to connect.
const CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// How long a plugin's request may take altogether, body included: a 16 MiB
/// answer, the most a manifest may ask for, at well under 1 Mbit/s.
const REQUEST_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(180);

/// How much of a streamed file is read from disk at once.
const FILE_PIECE: usize = 256 * 1024;

/// A file body as it goes: what comes before it, the file a piece at a time,
/// each piece read off the runtime's threads, and what comes after. At most
/// one piece is in memory, and no more than the size the gate was told is
/// sent, so a file that grows while it uploads can't outrun its length.
fn file_stream(
    body: std::sync::Arc<crate::network::FileBody>,
) -> BoxStream<'static, std::io::Result<Vec<u8>>> {
    use std::io::Read;
    let before = futures_util::stream::iter([Ok(body.before.clone())]);
    let after = futures_util::stream::iter([Ok(body.after.clone())]);
    let start = (body.path.clone(), None::<std::fs::File>, body.size);
    let pieces = futures_util::stream::unfold(Some(start), |state| async move {
        let (path, file, left) = state?;
        if left == 0 {
            return None;
        }
        let read = tokio::task::spawn_blocking(move || {
            let mut file = match file {
                Some(file) => file,
                None => std::fs::File::open(&path)?,
            };
            let mut piece = vec![0; FILE_PIECE.min(left as usize)];
            let read = file.read(&mut piece)?;
            if read == 0 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "the file got shorter while it was being sent",
                ));
            }
            piece.truncate(read);
            Ok((path, file, piece))
        })
        .await;
        match read {
            Ok(Ok((path, file, piece))) => {
                let left = left - piece.len() as u64;
                Some((Ok(piece), Some((path, Some(file), left))))
            }
            Ok(Err(error)) => Some((Err(error), None)),
            Err(error) => Some((Err(std::io::Error::other(error)), None)),
        }
    });
    before.chain(pieces).chain(after).boxed()
}

/// Opens one connection per request, to the addresses the gate resolved.
#[derive(Debug, Default)]
pub struct PinnedTransport;

impl Transport for PinnedTransport {
    fn send(&self, plan: ConnectPlan) -> BoxFuture<'static, Result<Served>> {
        Box::pin(send_pinned(plan, Vec::new()))
    }
}

/// The one name a request's client can look up, and the addresses it answers
/// with: those the gate checked, in the order it resolved them.
///
/// The client has no other resolver. A name that isn't the plan's gets an
/// error, not a lookup, so no path through the client (a different spelling,
/// a redirect that slipped through) can ever ask DNS again after the check.
struct PinnedNames {
    host: String,
    addresses: Vec<SocketAddr>,
}

impl reqwest::dns::Resolve for PinnedNames {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let answer: Result<reqwest::dns::Addrs, Box<dyn std::error::Error + Send + Sync>> =
            if name.as_str().eq_ignore_ascii_case(&self.host) {
                Ok(Box::new(self.addresses.clone().into_iter()))
            } else {
                Err(format!(
                    "`{}` isn't the name this request was checked for",
                    name.as_str()
                )
                .into())
            };
        Box::pin(std::future::ready(answer))
    }
}

/// The URL a plan asks for: its host as written, an IPv6 one in brackets.
fn plan_url(plan: &ConnectPlan) -> String {
    if plan.host.contains(':') {
        format!("https://[{}]:{}{}", plan.host, plan.port, plan.path)
    } else {
        format!("https://{}:{}{}", plan.host, plan.port, plan.path)
    }
}

/// Sends `plan`. `roots`, when there are any, are the only certificates
/// trusted instead of the system's: a test's own server, never the app's.
async fn send_pinned(plan: ConnectPlan, roots: Vec<reqwest::Certificate>) -> Result<Served> {
    // Only the addresses the gate checked, and every one of them: a
    // name that has an IPv6 address the computer can't route to (an
    // AAAA answer with no working IPv6, common on Windows, which puts
    // IPv6 first) would otherwise fail every request while its IPv4
    // address works. The connector tries them as Happy Eyeballs does
    // (RFC 6555): the first address's family in order, each with an
    // equal share of CONNECT_TIMEOUT, and the other family from
    // 300 ms on, the first connection to succeed winning. All of it,
    // TLS included, stays inside CONNECT_TIMEOUT.
    if plan.addresses.is_empty() {
        return Err(anyhow!("`{}` has no address to connect to", plan.host));
    }
    let pinned = PinnedNames {
        host: plan.host.clone(),
        addresses: plan
            .addresses
            .iter()
            .map(|address| SocketAddr::new(*address, plan.port))
            .collect(),
    };
    let mut builder = reqwest::Client::builder()
        // A proxy would resolve the name again and pick the address.
        .no_proxy()
        // The gate follows redirects itself, one checked hop at a time.
        .redirect(reqwest::redirect::Policy::none())
        .dns_resolver(std::sync::Arc::new(pinned))
        .https_only(true)
        .pool_max_idle_per_host(0)
        // A server that accepts and never answers would otherwise hold
        // one of the plugin's four places, and one of sixteen in all,
        // for as long as the app runs.
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(REQUEST_TIMEOUT);
    if !roots.is_empty() {
        builder = builder.tls_certs_only(roots);
    }
    let client = builder
        .build()
        .context("the plugin's HTTP client couldn't be built")?;

    let url = plan_url(&plan);
    let method = reqwest::Method::from_bytes(plan.method.as_bytes())
        .with_context(|| format!("`{}` isn't an HTTP method", plan.method))?;
    let mut request = client.request(method, url);
    // A form made here says its own type, with its boundary.
    let own_type = plan
        .file
        .as_ref()
        .is_some_and(|file| file.content_type.is_some());
    for (name, value) in &plan.headers {
        // reqwest writes these from the request it is building, and a
        // plan's copy would either double them or contradict it.
        if name.eq_ignore_ascii_case("host")
            || name.eq_ignore_ascii_case("content-length")
            || own_type && name.eq_ignore_ascii_case("content-type")
        {
            continue;
        }
        request = request.header(name.as_str(), value.as_str());
    }
    if let Some(body) = &plan.body {
        request = request.body(body.to_vec());
    }
    if let Some(file) = &plan.file {
        // A stream says no length of its own, and many file hosts
        // refuse a chunked upload, so the length goes as a header.
        request = request.header(reqwest::header::CONTENT_LENGTH, file.length());
        if let Some(kind) = &file.content_type {
            request = request.header(reqwest::header::CONTENT_TYPE, kind.as_str());
        }
        request = request.body(reqwest::Body::wrap_stream(file_stream(file.clone())));
    }

    let response = request.send().await.context("the request failed")?;
    let status = response.status().as_u16();
    // What answered, which after a redirect is the last hop's name.
    let url = response.url().to_string();
    let headers = response
        .headers()
        .iter()
        .filter_map(|(name, value)| {
            value
                .to_str()
                .ok()
                .map(|value| (name.to_string(), value.to_owned()))
        })
        .collect();
    // Streamed, so a body over its cap is stopped by dropping this
    // rather than by having already held all of it.
    let body: BoxStream<'static, Result<Vec<u8>>> = response
        .bytes_stream()
        .map(|chunk| {
            chunk
                .map(|bytes| bytes.to_vec())
                .map_err(anyhow::Error::from)
        })
        .boxed();
    Ok(Served {
        status,
        headers,
        url,
        body,
    })
}

#[cfg(test)]
mod tests;
