//! How Discord's connections are made, as the person set it under
//! Settings → Networks: what its settings (`network::settings`) apply.
use icebreak_discord_proto::net;
use std::time::Duration;

/// For places where Discord is blocked or slowed: packets sent before a
/// call's address discovery, as Discord Drover sends them, and a proxy for
/// Discord's HTTPS and WebSockets. Off unless turned on; see
/// `icebreak_discord_proto::net`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Connection {
    pub voice_prime: bool,
    /// The packets, in hex, each set apart by a comma; none set is
    /// Drover's `00, 01`.
    pub prime_packets: Option<String>,
    /// A packet of the person's own, in hex, sent before those, as
    /// Drover's `drover-packet.bin`.
    pub prime_extra: String,
    /// The pause before discovery, in ms; none set is Drover's 50.
    pub prime_delay_ms: Option<u32>,
    /// `http://`, `socks5://` or `socks5h://`, with an optional login;
    /// empty for none.
    pub proxy: String,
}

impl Connection {
    pub const MAX_DELAY_MS: u32 = net::MOST_DELAY.as_millis() as u32;

    /// The packets as written, or why they can't be read, whether or not
    /// priming is on.
    pub fn packets(&self) -> Result<net::Prime, String> {
        let text = self.prime_packets.as_deref().unwrap_or(net::DROVER_PACKETS);
        let mut packets =
            net::Prime::parse_packets(&self.prime_extra).map_err(|error| error.to_string())?;
        packets.extend(net::Prime::parse_packets(text).map_err(|error| error.to_string())?);
        let delay = self
            .prime_delay_ms
            .unwrap_or(net::DROVER_DELAY.as_millis() as u32);
        if delay > Self::MAX_DELAY_MS {
            return Err(format!("The wait is at most {} ms", Self::MAX_DELAY_MS));
        }
        Ok(net::Prime {
            packets,
            delay: Duration::from_millis(u64::from(delay)),
        })
    }

    /// The proxy, or why it can't be read; none while the field is empty.
    pub fn proxy(&self) -> Result<Option<net::Proxy>, String> {
        if self.proxy.trim().is_empty() {
            return Ok(None);
        }
        net::Proxy::parse(&self.proxy)
            .map(Some)
            .map_err(|error| format!("{error:#}"))
    }

    /// Why these can't be used, if they can't.
    pub fn check(&self) -> Result<(), String> {
        self.packets()?;
        self.proxy().map(drop)
    }

    /// Priming and the proxy as set now. A setting that can't be read is
    /// refused by [`Connection::check`] first.
    pub fn apply(&self) {
        net::set_prime(self.voice_prime.then(|| self.packets().ok()).flatten());
        let proxy = self.proxy().ok().flatten();
        if let Some(proxy) = &proxy {
            tracing::info!(host = %proxy.host, port = proxy.port, "Discord's connections go through a proxy");
        }
        net::set_proxy(proxy);
    }
}

#[cfg(test)]
mod tests {
    use super::Connection;

    #[test]
    fn a_connection_is_checked_before_it_is_applied() {
        let mut c = Connection {
            prime_delay_ms: Some(9999),
            ..Connection::default()
        };
        assert!(c.check().is_err());
        c.prime_delay_ms = None;
        c.prime_extra = "zz".into();
        assert!(
            c.check().is_err(),
            "bad hex is refused while priming is off"
        );
        c.prime_extra.clear();
        c.proxy = "bogus".into();
        assert!(c.check().is_err());
        c.proxy.clear();
        assert!(c.check().is_ok());
        assert_eq!(c.packets().unwrap().packets, vec![vec![0], vec![1]]);
    }
}
