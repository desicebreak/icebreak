//! The network gate: every request a plugin makes is decided and performed
//! here.
//!
//! A plugin has no socket of its own. The helper has no networking at all, and
//! a guest asks the parent for `http.fetch`, so this module is the only way out
//! of a plugin. It decides whether the request may happen and, through
//! [`Transport`], performs it. The same checks run for every hop of a redirect
//! chain: a server that answers 302 is as able to point a request at a private
//! address as a plugin is, and it isn't the plugin's fault that the first host
//! was allowed.
//!
//! Five things are refused outright:
//!
//! - anything but HTTPS. A plain request travels in the clear, and a grant for
//!   a host says nothing about the computers in between;
//! - Discord's own API, gateway, voice and CDN names. A plugin reaches Discord
//!   through Icebreak's curated actions and `media.get`, never with the
//!   account's credentials, so a plugin has no business talking to Discord
//!   itself;
//! - a host the manifest doesn't list and nobody has allowed;
//! - an address that isn't a public one — loopback, a home or office network, a
//!   carrier's range, link-local, a cloud metadata address, the unspecified
//!   address, multicast — because each of those reaches a machine that never
//!   expected a plugin to be able to reach it;
//! - anything past the plugin's response cap, or past its share of concurrent
//!   requests.
//!
//! Addresses are what gets checked, not names: the name is resolved here and
//! the transport connects to the addresses this module checked, so a resolver
//! that answers differently on the second lookup — DNS rebinding — finds that
//! nobody is left to connect anywhere.
//!
//! Loopback is the one deliberate exception, and it is its own capability: a
//! plugin that declared `network.local` and named one port may reach that port
//! on this computer and nothing else, which is how a plugin talks to a program
//! someone runs beside Icebreak.

use std::collections::BTreeMap;

use std::io::Write;

use std::net::IpAddr;

use std::path::{Path, PathBuf};

use std::sync::{Arc, Mutex, PoisonError, RwLock};

use anyhow::{Result, bail};

use futures_util::StreamExt;

use futures_util::future::BoxFuture;

use futures_util::stream::BoxStream;

use icebreak_plugin_api::PluginId;

use icebreak_plugin_api::call::{HttpRequest, HttpResponse, base64};

use icebreak_plugin_api::capability::{Capability, HostPattern, Permissions};

use icebreak_plugin_api::frame::MAX_FRAME;

use icebreak_plugin_api::limits;

use super::grants::{Ask, Grants};

use super::permissions::{Denial, check};

mod checked_method;
mod network_gate;
mod target;

pub use checked_method::*;
pub use target::*;

/// The `User-Agent` of every plugin request.
///
/// One fixed line for all plugins, and never Discord's client: a server that
/// sees this knows a plugin in Icebreak asked, and a plugin can't borrow the
/// browser identity Icebreak's own Discord traffic uses.
pub const USER_AGENT: &str = "Icebreak-Plugin/1";

/// Redirect hops one request may follow.
///
/// Each hop is a fresh decision, so the cost of allowing more is another dialog
/// at worst; five is above what a well-behaved service does and low enough that
/// a chain can't be used to walk a request around a limit.
pub const MAX_REDIRECTS: usize = 5;

/// The largest request body a plugin may send.
///
/// A body arrives base64 inside one frame, so this is what a frame carries once
/// the encoding is undone; asking for more would be asking for a frame that
/// can't be written.
pub const MAX_REQUEST_BODY_BYTES: u64 = (MAX_FRAME as u64) * 3 / 4;

/// The largest body that travels back inside one answer.
///
/// The answer crosses the pipe in a frame of [`MAX_FRAME`] bytes with base64
/// and JSON around it, leaving room for the head and the plugin's own fields. A
/// body above this is streamed to a file, and the answer says where.
pub const MAX_INLINE_BODY_BYTES: u64 = (MAX_FRAME as u64) * 3 / 4 - 16 * 1024;

/// Discord's own names: the API, the gateway, voice and the CDN.
const DISCORD_HOSTS: [&str; 6] = [
    "discord.com",
    "discordapp.com",
    "discordapp.net",
    "discord.gg",
    "discord.dev",
    "discord.media",
];

/// The methods a plugin may use.
///
/// A fixed set rather than any token: `CONNECT` would ask a server to open a
/// tunnel, and `TRACE` echoes the request back, and neither is something a
/// plugin needs to talk to an API.
const ALLOWED_METHODS: [&str; 7] = ["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS"];

/// The headers a request may not carry, whatever the plugin wrote.
///
/// `host` and `user-agent` are Icebreak's to set; `connection`, `content-length`,
/// `transfer-encoding` and `expect` describe a connection the transport owns;
/// and cookies and proxy credentials belong to no plugin, since nothing a
/// plugin may reach is a session it holds.
const WITHHELD_HEADERS: [&str; 11] = [
    "host",
    "user-agent",
    "connection",
    "content-length",
    "transfer-encoding",
    "expect",
    "te",
    "trailer",
    "upgrade",
    "cookie",
    "proxy-authorization",
];

/// One checked request, ready to send.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectPlan {
    pub method: String,
    pub host: String,
    pub port: u16,
    /// The request target: the path and query, as a server reads them.
    pub path: String,
    /// Every address the host resolved to, all of them checked. The transport
    /// connects to one of these and no other, which is what makes a second
    /// lookup unable to redirect the connection.
    pub addresses: Vec<IpAddr>,
    /// The headers to send, exactly these and in this order.
    pub headers: Vec<(String, String)>,
    /// The body, shared rather than copied so a redirect that keeps the method
    /// doesn't duplicate it.
    pub body: Option<Arc<[u8]>>,
    /// A body streamed from a file on disk instead, `http.fetch`'s
    /// `body_upload`: never read whole into memory.
    pub file: Option<Arc<FileBody>>,
}

/// A file sent as a request's body, read from disk as it goes: a held upload,
/// whole or as one part of a form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileBody {
    pub path: PathBuf,
    pub size: u64,
    /// What goes before and after the file: a form's fields and boundaries,
    /// or nothing.
    pub before: Vec<u8>,
    pub after: Vec<u8>,
    /// The `Content-Type` the body is sent with, a form's with its boundary;
    /// none leaves the plugin's own header.
    pub content_type: Option<String>,
}

impl FileBody {
    /// A held file, as the whole body or inside a `multipart/form-data` form
    /// with a boundary of its own.
    pub fn new(
        path: PathBuf,
        size: u64,
        name: &str,
        form: Option<&icebreak_plugin_api::call::UploadForm>,
    ) -> Result<Self, Denial> {
        let Some(form) = form else {
            return Ok(FileBody {
                path,
                size,
                before: Vec::new(),
                after: Vec::new(),
                content_type: None,
            });
        };
        let plain = |text: &str, what: &str| {
            if text
                .bytes()
                .any(|byte| byte.is_ascii_control() || byte == b'"')
            {
                Err(Denial::new(format!(
                    "the form's {what} `{text}` carries a quote or a control character"
                )))
            } else {
                Ok(())
            }
        };
        let field = form.field.as_deref().unwrap_or("file");
        let filename = form.filename.as_deref().unwrap_or(name);
        let content_type = form
            .content_type
            .as_deref()
            .unwrap_or("application/octet-stream");
        plain(field, "field")?;
        plain(filename, "file name")?;
        plain(content_type, "type")?;
        let boundary = format!("icebreak-{}", uuid::Uuid::new_v4().simple());
        let mut before = Vec::new();
        for (name, value) in &form.fields {
            plain(name, "field")?;
            before.extend_from_slice(
                format!(
                    "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
                )
                .as_bytes(),
            );
        }
        before.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{field}\"; \
                 filename=\"{filename}\"\r\nContent-Type: {content_type}\r\n\r\n"
            )
            .as_bytes(),
        );
        Ok(FileBody {
            path,
            size,
            before,
            after: format!("\r\n--{boundary}--\r\n").into_bytes(),
            content_type: Some(format!("multipart/form-data; boundary={boundary}")),
        })
    }

    /// The bytes the request's body has in all.
    pub fn length(&self) -> u64 {
        self.before.len() as u64 + self.size + self.after.len() as u64
    }
}

/// A response's head, and its body as it arrives.
pub struct Served {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    /// The URL that answered, for the plugin to see after redirects.
    pub url: String,
    /// The body in the pieces it arrived in. Dropping it abandons the rest,
    /// which is how a body over its cap is stopped.
    pub body: BoxStream<'static, Result<Vec<u8>>>,
}

/// The one place a socket is opened for a plugin.
///
/// The gate hands over a request it has already decided and resolved, so an
/// implementation has nothing left to interpret and must do exactly what the
/// plan says: connect to one of `plan.addresses`, use `plan.host` as the TLS
/// server name, send `plan.headers` as they are, and open one connection per
/// request, keeping nothing between them — no cookie jar, no connection pool,
/// no proxy, no reuse of a connection Discord's own traffic is on. A plugin
/// must not be able to touch Icebreak's session, or another plugin's, through
/// the transport.
pub trait Transport: Send + Sync {
    /// Sends one planned request.
    fn send(&self, plan: ConnectPlan) -> BoxFuture<'static, Result<Served>>;
}

/// Turns a name into the addresses a connection would use.
///
/// It is a trait because the check that matters is on the addresses, and a test
/// that needed a resolver to answer a particular way would otherwise need the
/// internet to be arranged to agree.
pub trait Resolver: Send + Sync {
    /// The addresses `host` has, in the order the system would try them.
    fn resolve(&self, host: String, port: u16) -> BoxFuture<'static, Result<Vec<IpAddr>>>;
}

/// The system's resolver, as every other request Icebreak makes uses.
#[derive(Debug, Default)]
pub struct SystemResolver;

impl Resolver for SystemResolver {
    fn resolve(&self, host: String, port: u16) -> BoxFuture<'static, Result<Vec<IpAddr>>> {
        Box::pin(async move {
            let mut addresses = Vec::new();
            for address in tokio::net::lookup_host((host.as_str(), port)).await? {
                if !addresses.contains(&address.ip()) {
                    addresses.push(address.ip());
                }
            }
            Ok(addresses)
        })
    }
}

/// What `fetch` decided.
#[derive(Debug)]
pub enum Outcome {
    /// Sent and answered, with the body read inside its cap.
    Done(Answer),
    /// The host isn't in the manifest and nobody has answered about it. The
    /// request is not sent: the caller keeps it and asks about `host`, then
    /// makes the request again once there is an answer.
    AwaitingConsent { host: String, asking: Asking },
}

/// What a request for a host nobody has answered about is waiting on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asking {
    /// No dialog about this host is up, so one is needed before anything can
    /// be sent.
    Opened,
    /// A dialog about this host is already up, and its answer completes this
    /// request too.
    Joined,
    /// A dialog about another host for this plugin is up. Only one is open at a
    /// time, so this request has to wait for the person to finish with that
    /// one, and the plugin is told to ask again.
    Busy,
}

/// A response the gate let through.
#[derive(Debug)]
pub struct Answer {
    pub response: HttpResponse,
    /// The bridge retains a completed file for http.read until release.
    pub body: Option<PathBuf>,
}

/// A URL, split into the parts the gate checks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    host: String,
    port: u16,
    path: String,
}
