//! The ICE servers LiveKit names in its join response, and a TURN client
//! for them: webrtc-rs's sans-I/O `rtc-turn`, driven beside str0m on the
//! peer's UDP socket, or over TCP or TLS to the server (`turn_link`). It
//! asks for this side's server-reflexive address (a STUN Binding, over UDP)
//! and allocates a relayed address, then carries the relayed candidate's
//! traffic as Send indications or ChannelData.

use std::collections::VecDeque;
use std::net::SocketAddr;
use std::time::Instant;

use bytes::BytesMut;
use livekit_protocol as proto;
use rtc_shared::{TransportContext, TransportMessage, TransportProtocol};
use rtc_turn::client::{Client, ClientConfig, Event};
use sansio::Protocol as _;
use tracing::{debug, warn};

/// How a client reaches its server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Transport {
    Udp,
    Tcp,
    Tls,
}

/// One server from the join response, resolved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct IceServer {
    pub(crate) address: SocketAddr,
    pub(crate) transport: Transport,
    /// The host the URL named, which TLS checks the certificate against.
    pub(crate) host: String,
    /// TURN, with its credentials; otherwise STUN only.
    pub(crate) turn: Option<(String, String)>,
}

/// What a URL from the join response names, before resolving its host.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Url {
    pub(crate) host: String,
    pub(crate) port: u16,
    pub(crate) transport: Transport,
    pub(crate) turn: bool,
}

/// Reads `stun:host[:port]`, `turn:host[:port][?transport=udp|tcp]` or
/// `turns:host[:port][?transport=tcp]` (TURN over TLS). STUN and TURN listen
/// on 3478 unless the URL says otherwise, TLS on 5349. TURN over DTLS isn't
/// supported.
pub(crate) fn parse_url(url: &str) -> Option<Url> {
    let (scheme, rest) = url.split_once(':')?;
    let (host_port, query) = rest.split_once('?').unwrap_or((rest, ""));
    let tcp = query
        .split('&')
        .any(|parameter| parameter.eq_ignore_ascii_case("transport=tcp"));
    let udp = query
        .split('&')
        .any(|parameter| parameter.eq_ignore_ascii_case("transport=udp"));
    let (transport, turn, default_port) = match scheme {
        "stun" => (Transport::Udp, false, 3478),
        "turn" if tcp => (Transport::Tcp, true, 3478),
        "turn" => (Transport::Udp, true, 3478),
        "turns" if !udp => (Transport::Tls, true, 5349),
        _ => return None,
    };
    let (host, port) = match host_port.rsplit_once(':') {
        Some((host, port)) if !host_port.ends_with(']') => (host, port.parse().ok()?),
        _ => (host_port, default_port),
    };
    let host = host.trim_start_matches('[').trim_end_matches(']');
    if host.is_empty() {
        return None;
    }
    Some(Url {
        host: host.to_owned(),
        port,
        transport,
        turn,
    })
}

/// Resolves the join response's servers, preferring addresses of the same
/// family as `local`. Servers that don't resolve are left out.
pub(crate) async fn resolve(servers: &[proto::IceServer], local: SocketAddr) -> Vec<IceServer> {
    let candidates: Vec<_> = servers
        .iter()
        .flat_map(|server| {
            server
                .urls
                .iter()
                .filter_map(move |url| match parse_url(url) {
                    Some(parsed) => Some((server, url, parsed)),
                    None => {
                        debug!(url, "ICE server not supported");
                        None
                    }
                })
        })
        .collect();
    let is_ipv4 = local.is_ipv4();
    let lookups: Vec<Option<SocketAddr>> =
        futures_util::future::join_all(candidates.iter().map(|(_, url, parsed)| {
            let url = url.as_str();
            let host = parsed.host.as_str();
            let port = parsed.port;
            async move {
                let result = tokio::net::lookup_host((host, port)).await;
                if result.is_err() {
                    debug!(url, "ICE server didn't resolve");
                }
                result
                    .ok()
                    .and_then(|mut addrs| addrs.find(|address| address.is_ipv4() == is_ipv4))
            }
        }))
        .await;
    let mut resolved = Vec::new();
    for ((server, _, parsed), address) in candidates.into_iter().zip(lookups) {
        let Some(address) = address else {
            continue;
        };
        let turn = parsed
            .turn
            .then(|| (server.username.clone(), server.credential.clone()));
        let server = IceServer {
            address,
            transport: parsed.transport,
            host: parsed.host,
            turn,
        };
        if !resolved.contains(&server) {
            resolved.push(server);
        }
    }
    resolved
}

/// What the TURN client learned.
pub(crate) enum TurnEvent {
    /// This side's address as the server sees it.
    Reflexive(SocketAddr),
    /// The relayed address the server allocated.
    Relayed(SocketAddr),
    /// Data from `peer` through the relay.
    Data { peer: SocketAddr, data: Vec<u8> },
}

/// A TURN (and STUN) client for one server.
pub(crate) struct Turn {
    client: Client,
    server: SocketAddr,
    transport: Transport,
    local: SocketAddr,
    relayed: Option<SocketAddr>,
    /// Whether to allocate, or only ask for the reflexive address.
    allocate: bool,
    events: VecDeque<TurnEvent>,
}

impl Turn {
    pub(crate) fn new(server: &IceServer, local: SocketAddr) -> Option<Self> {
        let (username, password) = server.turn.clone().unwrap_or_default();
        let address = server.address.to_string();
        let protocol = protocol(server.transport);
        let config = ClientConfig {
            stun_serv_addr: address.clone(),
            turn_serv_addr: if server.turn.is_some() {
                address
            } else {
                String::new()
            },
            local_addr: local,
            transport_protocol: protocol,
            username,
            password,
            ..ClientConfig::default()
        };
        let crypto = rtc_turn::crypto::default_provider()
            .inspect_err(|error| warn!(%error, "no crypto for TURN"))
            .ok()?;
        let client = Client::new(config, crypto)
            .inspect_err(|error| warn!(%error, "couldn't start the TURN client"))
            .ok()?;
        Some(Self {
            client,
            server: server.address,
            transport: server.transport,
            local,
            relayed: None,
            allocate: server.turn.is_some(),
            events: VecDeque::new(),
        })
    }

    pub(crate) fn server(&self) -> SocketAddr {
        self.server
    }

    pub(crate) fn transport(&self) -> Transport {
        self.transport
    }

    pub(crate) fn relayed(&self) -> Option<SocketAddr> {
        self.relayed
    }

    /// Asks for the reflexive address over UDP and, from a TURN server, an
    /// allocation. What a server sees over TCP isn't an address UDP comes
    /// from.
    pub(crate) fn start(&mut self, now: Instant) {
        if self.transport == Transport::Udp
            && let Err(error) = self.client.send_binding_request(now)
        {
            debug!(%error, "STUN binding request failed");
        }
        if self.allocate
            && let Err(error) = self.client.allocate(now)
        {
            debug!(%error, "TURN allocation failed");
        }
    }

    /// Takes a datagram, or a message read from the stream, from the server.
    pub(crate) fn receive(&mut self, now: Instant, data: &[u8]) {
        let message = TransportMessage {
            now,
            transport: self.context(),
            message: BytesMut::from(data),
        };
        if let Err(error) = self.client.handle_read(message) {
            debug!(%error, "TURN server's message refused");
        }
        self.collect();
    }

    /// Sends `data` to `peer` through the relay. Until the server permits
    /// the peer, this asks it to and drops the data: ICE checks repeat.
    pub(crate) fn send(&mut self, now: Instant, peer: SocketAddr, data: &[u8]) {
        let Some(relayed) = self.relayed else {
            return;
        };
        let Ok(mut relay) = self.client.relay(relayed) else {
            return;
        };
        if let Err(error) = relay.create_permission(now, peer) {
            debug!(%error, %peer, "TURN permission failed");
        }
        if let Err(error) = relay.send_to(now, data, peer) {
            debug!(%error, %peer, "TURN send dropped");
        }
    }

    pub(crate) fn timeout(&mut self) -> Option<Instant> {
        self.client.poll_timeout()
    }

    pub(crate) fn handle_timeout(&mut self, now: Instant) {
        if let Err(error) = self.client.handle_timeout(now) {
            debug!(%error, "TURN timeout handling failed");
        }
        self.collect();
    }

    /// The next datagram or message to send to the server.
    pub(crate) fn transmit(&mut self) -> Option<(SocketAddr, BytesMut)> {
        self.client
            .poll_write()
            .map(|transmit| (transmit.transport.peer_addr, transmit.message))
    }

    pub(crate) fn event(&mut self) -> Option<TurnEvent> {
        self.events.pop_front()
    }

    fn context(&self) -> TransportContext {
        TransportContext {
            local_addr: self.local,
            peer_addr: self.server,
            transport_protocol: protocol(self.transport),
            ecn: None,
        }
    }

    fn collect(&mut self) {
        while let Some(event) = self.client.poll_event() {
            let event = match event {
                Event::BindingResponse(_, address) => TurnEvent::Reflexive(address),
                Event::AllocateResponse(_, address) => {
                    self.relayed = Some(address);
                    TurnEvent::Relayed(address)
                }
                Event::DataIndicationOrChannelData(_, peer, data) => TurnEvent::Data {
                    peer,
                    data: data.to_vec(),
                },
                Event::AllocateError(_, error) => {
                    warn!(server = %self.server, %error, "TURN allocation refused");
                    continue;
                }
                other => {
                    debug!(server = %self.server, ?other, "TURN event");
                    continue;
                }
            };
            self.events.push_back(event);
        }
    }
}

fn protocol(transport: Transport) -> TransportProtocol {
    match transport {
        Transport::Udp => TransportProtocol::UDP,
        Transport::Tcp | Transport::Tls => TransportProtocol::TCP,
    }
}

#[cfg(test)]
mod tests {
    use super::{Transport, Url, parse_url};

    fn url(host: &str, port: u16, transport: Transport, turn: bool) -> Option<Url> {
        Some(Url {
            host: host.to_owned(),
            port,
            transport,
            turn,
        })
    }

    #[test]
    fn reads_livekit_ice_urls() {
        assert_eq!(
            parse_url("turn:turn.example.com:3478?transport=udp"),
            url("turn.example.com", 3478, Transport::Udp, true)
        );
        assert_eq!(
            parse_url("stun:127.0.0.1:3478"),
            url("127.0.0.1", 3478, Transport::Udp, false)
        );
        assert_eq!(
            parse_url("stun:stun.example.com"),
            url("stun.example.com", 3478, Transport::Udp, false)
        );
        assert_eq!(
            parse_url("turn:turn.example.com:443?transport=tcp"),
            url("turn.example.com", 443, Transport::Tcp, true)
        );
        // LiveKit's own TURN over TLS, as its join response names it.
        assert_eq!(
            parse_url("turns:turn.example.com:443?transport=tcp"),
            url("turn.example.com", 443, Transport::Tls, true)
        );
        assert_eq!(
            parse_url("turns:turn.example.com"),
            url("turn.example.com", 5349, Transport::Tls, true)
        );
        assert_eq!(
            parse_url("turn:[::1]:3479"),
            url("::1", 3479, Transport::Udp, true)
        );
        assert_eq!(parse_url("turns:turn.example.com?transport=udp"), None);
        assert_eq!(parse_url("http://example.com"), None);
    }
}
