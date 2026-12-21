use super::*;

impl Target {
    /// Splits `url`, refusing anything that isn't a plain HTTPS URL.
    ///
    /// The parse is deliberately narrow. A URL that needs a rule from the RFC
    /// Icebreak doesn't implement — user information, a percent-encoded host, a
    /// fragment, an international name written as itself — is refused rather
    /// than guessed at, because the guess would be made by the checker and used
    /// by the transport, and the two would disagree about which host is meant.
    pub fn parse(url: &str) -> Result<Self, Denial> {
        let (scheme, rest) = url.split_once("://").ok_or_else(|| {
            Denial::new("a plugin's request needs a URL, as in https://api.example.com/x")
        })?;
        let scheme = scheme.to_ascii_lowercase();
        if scheme != "https" {
            return Err(Denial::new(format!(
                "a plugin's request must be HTTPS, and this one is `{scheme}`"
            )));
        }
        let (authority, path) = match rest.find(['/', '?', '#']) {
            Some(cut) => (&rest[..cut], &rest[cut..]),
            None => (rest, "/"),
        };
        if authority.is_empty() {
            return Err(Denial::new("a plugin's request must name a host"));
        }
        if authority.contains('@') {
            return Err(Denial::new(
                "a plugin's request may not carry a user name or password in its URL",
            ));
        }
        let (host, port) = split_authority(authority)?;
        let path = match path.find('#') {
            Some(cut) => &path[..cut],
            None => path,
        };
        let path = if path.starts_with('/') { path } else { "/" };
        Ok(Target {
            host,
            port,
            path: path.to_owned(),
        })
    }

    /// The host, in lowercase, as a request and a grant name it.
    pub fn host(&self) -> &str {
        &self.host
    }

    /// The port, 443 when the URL doesn't say.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// The path and query, as a server reads them.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// The URL as it would be written back out.
    pub fn url(&self) -> String {
        let host = if self.host.contains(':') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        if self.port == 443 {
            format!("https://{host}{}", self.path)
        } else {
            format!("https://{host}:{}{}", self.port, self.path)
        }
    }

    /// The host as a `Host` header writes it.
    pub(super) fn authority(&self) -> String {
        if self.port == 443 {
            self.host.clone()
        } else if self.host.contains(':') {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }

    /// Where a redirect sent the request.
    ///
    /// An absolute URL, a path on the same host, or the `//host/path` form that
    /// keeps the scheme; a relative path is refused, since resolving one means
    /// picking a base directory rule and a plugin's request should name where it
    /// goes.
    pub fn resolve_location(&self, location: &str) -> Result<Self, Denial> {
        let location = location.trim();
        if location.is_empty() {
            return Err(Denial::new("a redirect must say where to go"));
        }
        if let Some(rest) = location.strip_prefix("//") {
            return Target::parse(&format!("https://{rest}"));
        }
        if location.contains("://") {
            return Target::parse(location);
        }
        if !location.starts_with('/') {
            return Err(Denial::new(format!(
                "this redirect names `{location}`, which isn't a URL or an absolute path"
            )));
        }
        let path = match location.find('#') {
            Some(cut) => &location[..cut],
            None => location,
        };
        Ok(Target {
            host: self.host.clone(),
            port: self.port,
            path: path.to_owned(),
        })
    }
}

/// Splits an authority into a checked host and port.
pub(super) fn split_authority(authority: &str) -> Result<(String, u16), Denial> {
    let (host, port) = match authority.strip_prefix('[') {
        Some(rest) => {
            let (host, after) = rest
                .split_once(']')
                .ok_or_else(|| Denial::new("an IPv6 address in a URL is written in brackets"))?;
            let port =
                match after {
                    "" => None,
                    other => Some(other.strip_prefix(':').ok_or_else(|| {
                        Denial::new("a URL's port follows its host after a colon")
                    })?),
                };
            (host.to_owned(), port)
        }
        None => {
            if authority.matches(':').count() > 1 {
                return Err(Denial::new(
                    "an IPv6 address in a URL is written in brackets",
                ));
            }
            match authority.rsplit_once(':') {
                Some((host, port)) => (host.to_owned(), Some(port)),
                None => (authority.to_owned(), None),
            }
        }
    };
    if host.is_empty() {
        return Err(Denial::new("a plugin's request must name a host"));
    }
    if !host.is_ascii() {
        return Err(Denial::new(
            "a host name must be written in ASCII; an international name is written as punycode",
        ));
    }
    let host = host.to_ascii_lowercase();
    let is_address = host.parse::<IpAddr>().is_ok();
    if host.len() > HostPattern::MAX_LEN
        || host.starts_with('.')
        || host.ends_with('.')
        || host.contains("..")
        || (!is_address
            && !host
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'.'))
    {
        return Err(Denial::new(format!("`{host}` isn't a host name")));
    }
    let port = match port {
        Some(text) => text
            .parse::<u16>()
            .map_err(|_| Denial::new(format!("`{text}` isn't a port")))?,
        None => 443,
    };
    if port == 0 {
        return Err(Denial::new("a request may not go to port 0"));
    }
    Ok((host, port))
}

/// Whether `target` is one soundboard sound's file on Discord's CDN, in the
/// one form the soundboard itself downloads it:
/// `https://cdn.discordapp.com/soundboard-sounds/<id>`, no query, port 443.
/// The one address on Discord's hosts a plugin may reach, with
/// `voice.soundboard` and `GET`: a sound file, public, that the request
/// carries nothing of the account to (`Icebreak-Plugin/1`, no cookie, no
/// token), as Discord's ExitSounds plays a sound's preview from it.
pub fn is_soundboard_sound(target: &Target) -> bool {
    target.host().eq_ignore_ascii_case("cdn.discordapp.com")
        && target.port() == 443
        && target
            .path()
            .strip_prefix("/soundboard-sounds/")
            .is_some_and(|id| {
                (1..=20).contains(&id.len()) && id.bytes().all(|byte| byte.is_ascii_digit())
            })
}

/// Whether `host` is one of Discord's own names, or below one.
pub fn is_discord_host(host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    DISCORD_HOSTS
        .iter()
        .any(|name| host == *name || host.ends_with(&format!(".{name}")))
}

/// Whether `host` names this computer, by the names reserved for it.
///
/// These are the only hosts `network.local` reaches, and they are recognised
/// before any grant: a person is never asked to allow a request to a machine
/// that answers with whatever is behind it.
pub fn is_loopback_host(host: &str) -> bool {
    if host.eq_ignore_ascii_case("localhost") {
        return true;
    }
    match host.parse::<IpAddr>() {
        Ok(address) => match address {
            IpAddr::V4(v4) => v4.is_loopback(),
            IpAddr::V6(v6) => v6.is_loopback(),
        },
        Err(_) => false,
    }
}

/// Why an address can't be connected to, in a phrase a person can read.
///
/// `None` means the address is a public one. The list is written out rather
/// than left to a library's idea of "global", because this is the rule that
/// keeps a plugin away from the machine it runs on and from the metadata
/// service of the cloud that machine is rented from.
pub fn address_problem(address: IpAddr) -> Option<&'static str> {
    match address {
        IpAddr::V4(v4) => {
            let octets = v4.octets();
            if v4.is_loopback() {
                Some("is this computer's loopback")
            } else if v4.is_unspecified() {
                Some("is the unspecified address")
            } else if v4.is_link_local() {
                if octets == [169, 254, 169, 254] {
                    Some("is a cloud metadata address")
                } else {
                    Some("is link-local")
                }
            } else if v4.is_private() {
                Some("is on a private network")
            } else if v4.is_broadcast() || v4.is_multicast() {
                Some("is a broadcast or multicast address")
            } else if octets[0] == 100 && (octets[1] & 0xc0) == 64 {
                Some("is on a carrier's private range")
            } else if octets[0] == 0 {
                Some("is on the reserved 0.0.0.0/8 range")
            } else if octets[0] >= 240 {
                Some("is on the reserved 240.0.0.0/4 range")
            } else if octets[0] == 198 && (octets[1] & 0xfe) == 18 {
                Some("is on the benchmarking range, which stays inside a network")
            } else if octets[..3] == [192, 0, 0] {
                Some("is on the IETF's protocol range")
            } else {
                None
            }
        }
        IpAddr::V6(v6) => {
            // An address that is really an IPv4 one, written the IPv6 way, is
            // checked as what it reaches: `::ffff:169.254.169.254` is the
            // metadata service however it is spelt.
            if let Some(v4) = v6.to_ipv4_mapped() {
                return address_problem(IpAddr::V4(v4));
            }
            let segments = v6.segments();
            if v6.is_loopback() {
                Some("is this computer's loopback")
            } else if v6.is_unspecified() {
                Some("is the unspecified address")
            } else if v6.is_multicast() {
                Some("is a multicast address")
            } else if segments[..6] == [0, 0, 0, 0, 0, 0] {
                Some("is an IPv4 address written the old IPv6 way")
            } else if segments[0] & 0xfe00 == 0xfc00 {
                // fc00::/7: unique local, the IPv6 answer to a home network.
                Some("is on a private network")
            } else if segments[0] & 0xffc0 == 0xfe80 {
                Some("is link-local")
            } else if segments[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
                // 64:ff9b::/96, NAT64's well-known prefix: what it reaches is
                // the IPv4 address in its last 32 bits.
                let [a, b] = [segments[6], segments[7]];
                address_problem(IpAddr::V4(std::net::Ipv4Addr::new(
                    (a >> 8) as u8,
                    a as u8,
                    (b >> 8) as u8,
                    b as u8,
                )))
            } else if segments[0] == 0x64 && segments[1] == 0xff9b && segments[2] == 1 {
                Some("is on a network's own NAT64 range")
            } else if segments[0] == 0x2002 {
                // 6to4: the IPv4 address it tunnels to is the next 32 bits.
                let [a, b] = [segments[1], segments[2]];
                address_problem(IpAddr::V4(std::net::Ipv4Addr::new(
                    (a >> 8) as u8,
                    a as u8,
                    (b >> 8) as u8,
                    b as u8,
                )))
            } else if segments[0] == 0x2001 && segments[1] == 0 {
                Some("is a Teredo tunnel, which hides where it goes")
            } else {
                None
            }
        }
    }
}

/// The cap a response is read under, from what the manifest asked for.
///
/// A manifest that asks for nothing gets the default, and one that asks for
/// more than consent may raise the cap to gets the ceiling: the number in the
/// manifest is a request, and the ceiling is the one Icebreak promised.
pub fn read_cap(asked: u64) -> u64 {
    match asked {
        0 => limits::MAX_HTTP_RESPONSE_BYTES,
        asked => asked.min(limits::MAX_HTTP_RESPONSE_CONSENTED_BYTES),
    }
}

/// Requests in flight, per plugin and in total.
#[derive(Debug, Default)]
pub(super) struct InFlight {
    pub(super) total: usize,
    pub(super) per: BTreeMap<PluginId, usize>,
}

#[derive(Debug, Default)]
pub(super) struct Slots {
    pub(super) in_flight: Mutex<InFlight>,
}

impl Slots {
    pub(super) fn acquire(self: &Arc<Self>, plugin: &PluginId) -> Result<Slot, Denial> {
        let mut in_flight = self
            .in_flight
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let held = in_flight.per.get(plugin).copied().unwrap_or_default();
        if held >= limits::MAX_HTTP_IN_FLIGHT {
            return Err(Denial::new(format!(
                "this plugin already has {} requests in flight, which is its limit",
                limits::MAX_HTTP_IN_FLIGHT
            )));
        }
        if in_flight.total >= limits::MAX_HTTP_IN_FLIGHT_TOTAL {
            return Err(Denial::new(
                "Icebreak is already handling as many plugin requests as it allows at once",
            ));
        }
        in_flight.total += 1;
        *in_flight.per.entry(plugin.clone()).or_default() += 1;
        Ok(Slot {
            slots: Arc::clone(self),
            plugin: plugin.clone(),
        })
    }

    pub(super) fn release(&self, plugin: &PluginId) {
        let mut in_flight = self
            .in_flight
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        in_flight.total = in_flight.total.saturating_sub(1);
        if let Some(held) = in_flight.per.get_mut(plugin) {
            *held = held.saturating_sub(1);
            if *held == 0 {
                in_flight.per.remove(plugin);
            }
        }
    }
}

/// One request's place in the limits, given back when it is dropped.
///
/// It is given back by `Drop` rather than by each return path, so an error, a
/// refusal from the transport or a panic on the way out all free the place: a
/// plugin that fails its requests still can't wedge the limit shut.
pub(super) struct Slot {
    pub(super) slots: Arc<Slots>,
    pub(super) plugin: PluginId,
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.slots.release(&self.plugin);
    }
}

/// The gate every plugin request goes through.
pub struct NetworkGate {
    pub(super) grants: Arc<Grants>,
    pub(super) transport: Arc<dyn Transport>,
    pub(super) resolver: Arc<dyn Resolver>,
    /// Where a body too large for one answer is streamed.
    pub(super) scratch: PathBuf,
    pub(super) declared: RwLock<BTreeMap<PluginId, Permissions>>,
    pub(super) slots: Arc<Slots>,
}
