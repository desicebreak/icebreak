//! Which Fluxer instance an account is on, what it says it offers, and which
//! addresses Icebreak will and will not talk to for it.
//!
//! Nothing here is hard-coded for Fluxer's own instance: `https://fluxer.com`
//! discovers itself the same way a self-hosted server does. The only thing an
//! origin contributes is its address; every endpoint Icebreak then uses comes
//! from that server's `/.well-known/fluxer` document.

use std::net::IpAddr;

use url::Url;

use crate::error::Error;

/// Fluxer's own instance, offered as a shortcut, not as a special case.
pub const OFFICIAL_ORIGIN: &str = "https://fluxer.com";

/// The path a Fluxer instance publishes its endpoints at.
pub const WELL_KNOWN_PATH: &str = "/.well-known/fluxer";

/// What a discovery fetch may cost, and how far it may wander.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    /// Redirects followed before the fetch is failed.
    pub max_redirects: u8,
    /// Bytes read from one response.
    pub max_bytes: usize,
    /// Bytes of one response after decompression.
    pub max_decompressed_bytes: usize,
    /// How deeply the discovery document's JSON may nest.
    pub max_json_depth: usize,
    /// How long the whole fetch, redirects included, may take.
    pub timeout_ms: u64,
}

impl Default for Bounds {
    fn default() -> Self {
        Self {
            max_redirects: 3,
            max_bytes: 512 * 1024,
            max_decompressed_bytes: 2 * 1024 * 1024,
            max_json_depth: 32,
            timeout_ms: 10_000,
        }
    }
}

/// One response, as a discovery fetch saw it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fetched {
    /// The status the instance answered with.
    pub status: u16,
    /// Where it pointed, for a redirect.
    pub location: Option<String>,
    /// The body, already decompressed and already within [`Bounds`].
    pub body: Vec<u8>,
}

/// How a discovery fetch reaches the network.
///
/// The crate never opens a socket itself: the caller supplies the transport,
/// which is what lets a test drive discovery without a server, and what lets
/// the desktop apply its own proxy and TLS settings.
pub trait DiscoveryTransport {
    /// GETs `url`, following nothing: a redirect comes back as a 3xx with its
    /// `location`.
    fn get(&self, url: &Url, bounds: &Bounds) -> Result<Fetched, Error>;
}

/// How a host name is resolved, so an instance's addresses can be checked
/// before anything connects to it.
pub trait Resolver {
    /// Every address `host` currently resolves to.
    fn resolve(&self, host: &str) -> Result<Vec<IpAddr>, Error>;
}

mod address;
mod document;
mod endpoints;

pub use address::{AddressPolicy, Origin, is_public};
pub use document::*;
pub use endpoints::{Endpoints, RawEndpoints};

#[cfg(test)]
mod tests;
