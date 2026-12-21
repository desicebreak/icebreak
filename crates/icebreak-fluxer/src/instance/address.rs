//! Which addresses Icebreak will talk to for an instance, and an origin read
//! and checked against that policy.

use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use url::{Host, Url};

use super::{Resolver, WELL_KNOWN_PATH};
use crate::error::Error;
use crate::id::FluxerInstanceKey;

/// Whether Icebreak may talk to private addresses, which is off unless the
/// person adding an account says otherwise for a server on their own network.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AddressPolicy {
    /// Talk to loopback, private, link-local and unique-local addresses.
    pub allow_local: bool,
}

impl AddressPolicy {
    /// Refuses `host` unless every address it resolves to is public.
    ///
    /// This is checked on each connection, not once at sign-in, so a name that
    /// starts answering with a private address afterwards is refused then.
    pub fn check(&self, host: &str, resolver: &dyn Resolver) -> Result<(), Error> {
        if self.allow_local {
            return Ok(());
        }
        let addresses = match Host::parse(host) {
            // A literal address needs no resolver, and no DNS rebinding either.
            Ok(Host::Ipv4(address)) => vec![IpAddr::V4(address)],
            Ok(Host::Ipv6(address)) => vec![IpAddr::V6(address)],
            _ => resolver.resolve(host)?,
        };
        if addresses.is_empty() {
            return Err(Error::transport(format!("{host} has no address")));
        }
        for address in &addresses {
            if !is_public(*address) {
                return Err(Error::capability(format!(
                    "{host} is on a private network; allow that instance explicitly to reach it"
                )));
            }
        }
        Ok(())
    }
}

/// Whether an address is one Icebreak will reach without being asked to.
#[must_use]
pub fn is_public(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(address) => is_public_v4(address),
        IpAddr::V6(address) => is_public_v6(address),
    }
}

fn is_public_v4(address: Ipv4Addr) -> bool {
    let [a, b, ..] = address.octets();
    !(address.is_loopback()
        || address.is_private()
        || address.is_link_local()
        || address.is_broadcast()
        || address.is_documentation()
        || address.is_multicast()
        || address.is_unspecified()
        // 0.0.0.0/8, "this network", and 100.64.0.0/10, carrier grade NAT.
        || a == 0
        || (a == 100 && (64..=127).contains(&b))
        // 192.0.0.0/24, protocol assignments, and 198.18.0.0/15, benchmarking.
        || (a == 192 && b == 0)
        || (a == 198 && (b == 18 || b == 19))
        // 240.0.0.0/4, reserved.
        || a >= 240)
}

fn is_public_v6(address: Ipv6Addr) -> bool {
    if let Some(mapped) = address.to_ipv4_mapped() {
        return is_public_v4(mapped);
    }
    let segments = address.segments();
    let first = segments[0];
    !(address.is_loopback()
        || address.is_unspecified()
        || address.is_multicast()
        // fe80::/10, link-local, and fc00::/7, unique-local.
        || (first & 0xffc0) == 0xfe80
        || (first & 0xfe00) == 0xfc00
        // fec0::/10, deprecated site-local.
        || (first & 0xffc0) == 0xfec0)
}

/// An instance's origin, normalised: what Icebreak stores and compares, and what
/// an entered origin must be before any account is made for it.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Origin {
    url: Url,
}

impl Origin {
    /// Reads what a person typed, keeping it only if it names an instance.
    ///
    /// Trims the input, requires an absolute `https` origin (or `http` for a
    /// local instance the policy allows), refuses credentials, a query and a
    /// fragment, lower-cases and IDNA-normalises the host, drops a default
    /// port, and keeps a path that is not `/` exactly as given.
    pub fn parse(input: &str, policy: AddressPolicy) -> Result<Self, Error> {
        let text = input.trim();
        if text.is_empty() {
            return Err(Error::validation("the instance address is empty"));
        }
        let url = Url::parse(text).map_err(|_| {
            Error::validation("the instance address is not a URL such as https://fluxer.com")
        })?;
        let scheme = url.scheme();
        let local = policy.allow_local;
        if scheme != "https" && !(local && scheme == "http") {
            return Err(Error::validation(if local {
                "the instance address must start with https:// (or http:// for a local instance)"
            } else {
                "the instance address must start with https://"
            }));
        }
        if !url.username().is_empty() || url.password().is_some() {
            return Err(Error::validation(
                "the instance address has a user name or password in it",
            ));
        }
        if url.query().is_some() {
            return Err(Error::validation("the instance address has a query in it"));
        }
        if url.fragment().is_some() {
            return Err(Error::validation(
                "the instance address has a fragment in it",
            ));
        }
        let host = url
            .host_str()
            .ok_or_else(|| Error::validation("the instance address has no host"))?
            .to_owned();
        if host.is_empty() {
            return Err(Error::validation("the instance address has no host"));
        }
        // `Url` has already lower-cased and IDNA-normalised the host, and
        // removed a default port; a trailing dot is the same host without it.
        let mut url = url;
        let host = host.trim_end_matches('.').to_owned();
        if host.is_empty() {
            return Err(Error::validation("the instance address has no host"));
        }
        if host == "localhost" && !local {
            return Err(Error::capability(
                "the instance is on this machine; allow a local instance explicitly to reach it",
            ));
        }
        url.set_host(Some(&host))
            .map_err(|_| Error::validation("the instance address has no host"))?;
        let mut origin = Self { url };
        origin.url.set_query(None);
        origin.url.set_fragment(None);
        Ok(origin)
    }

    /// The origin as text, which is how an account stores and compares it.
    #[must_use]
    pub fn key(&self) -> FluxerInstanceKey {
        FluxerInstanceKey::parse(self.url.as_str())
            .unwrap_or_else(|_| FluxerInstanceKey::official())
    }

    /// The origin's URL.
    #[must_use]
    pub const fn as_url(&self) -> &Url {
        &self.url
    }

    /// The host, without its port.
    #[must_use]
    pub fn host(&self) -> &str {
        self.url.host_str().unwrap_or_default()
    }

    /// Where the instance publishes its discovery document.
    #[must_use]
    pub fn discovery_url(&self) -> Url {
        let mut url = self.url.clone();
        url.set_path(WELL_KNOWN_PATH);
        url
    }

    /// Refuses the instance unless its host is allowed by `policy`.
    pub fn check_policy(
        &self,
        policy: AddressPolicy,
        resolver: &dyn Resolver,
    ) -> Result<(), Error> {
        policy.check(self.host(), resolver)
    }
}

impl fmt::Display for Origin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.url.as_str().trim_end_matches('/'))
    }
}

impl fmt::Debug for Origin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Origin({self})")
    }
}
