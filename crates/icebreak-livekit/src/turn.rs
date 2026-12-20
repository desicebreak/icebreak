//! The ICE servers LiveKit names in its join response, and a TURN client
//! for them: webrtc-rs's sans-I/O `rtc-turn`, driven beside str0m on the
//! peer's UDP socket. It asks for this side's server-reflexive address
//! (a STUN Binding) and allocates a relayed address, then carries the
//! relayed candidate's traffic as Send indications or ChannelData.

use std::collections::VecDeque;
use std::net::SocketAddr;
use std::time::Instant;

use bytes::BytesMut;
use livekit_protocol as proto;
use rtc_shared::{TransportContext, TransportMessage, TransportProtocol};
use rtc_turn::client::{Client, ClientConfig, Event};
use sansio::Protocol as _;
use tracing::{debug, warn};

/// One server from the join response, resolved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct IceServer {
    pub(crate) address: SocketAddr,
    /// TURN, with its credentials; otherwise STUN only.
    pub(crate) turn: Option<(String, String)>,
}

/// What a URL from the join response names, before resolving its host:
/// `stun:host[:port]`, or `turn:host[:port][?transport=udp]` with the
/// server's credentials. TURN over TCP or TLS (`turns:`) isn't supported.
pub(crate) fn parse_url(url: &str) -> Option<(String, bool)> {
    let (scheme, rest) = url.split_once(':')?;
    let (host_port, query) = rest.split_once('?').unwrap_or((rest, ""));
    let turn = match scheme {
        "stun" => false,
        "turn" if !query.contains("transport=tcp") => true,
        _ => return None,
    };
    let host_port = if host_port
        .rsplit_once(':')
        .is_some_and(|(_, port)| port.parse::<u16>().is_ok())
        && !host_port.ends_with(']')
    {
        host_port.to_owned()
    } else {
        format!("{host_port}:3478")
    };
    Some((host_port, turn))
}

/// Resolves the join response's servers, preferring addresses of the same
/// family as `local`. Servers that don't resolve are left out.
pub(crate) async fn resolve(servers: &[proto::IceServer], local: SocketAddr) -> Vec<IceServer> {
    let mut resolved = Vec::new();
    for server in servers {
        for url in &server.urls {
            let Some((host_port, turn)) = parse_url(url) else {
                debug!(url, "ICE server not supported");
                continue;
            };
            let Ok(mut addresses) = tokio::net::lookup_host(&host_port).await else {
                debug!(url, "ICE server didn't resolve");
                continue;
            };
            let Some(address) = addresses.find(|address| address.is_ipv4() == local.is_ipv4())
            else {
                continue;
            };
            let turn = turn.then(|| (server.username.clone(), server.credential.clone()));
            let server = IceServer { address, turn };
            if !resolved.contains(&server) {
                resolved.push(server);
            }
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
        let config = ClientConfig {
            stun_serv_addr: address.clone(),
            turn_serv_addr: if server.turn.is_some() {
                address
            } else {
                String::new()
            },
            local_addr: local,
            transport_protocol: TransportProtocol::UDP,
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
            local,
            relayed: None,
            allocate: server.turn.is_some(),
            events: VecDeque::new(),
        })
    }

    pub(crate) fn server(&self) -> SocketAddr {
        self.server
    }

    pub(crate) fn relayed(&self) -> Option<SocketAddr> {
        self.relayed
    }

    /// Asks for the reflexive address and, from a TURN server, an allocation.
    pub(crate) fn start(&mut self, now: Instant) {
        if let Err(error) = self.client.send_binding_request(now) {
            debug!(%error, "STUN binding request failed");
        }
        if self.allocate
            && let Err(error) = self.client.allocate(now)
        {
            debug!(%error, "TURN allocation failed");
        }
    }

    /// Takes a datagram from the server.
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

    /// The next datagram to send to the server.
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
            transport_protocol: TransportProtocol::UDP,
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

#[cfg(test)]
mod tests {
    use super::parse_url;

    #[test]
    fn reads_livekit_ice_urls() {
        assert_eq!(
            parse_url("turn:turn.example.com:3478?transport=udp"),
            Some(("turn.example.com:3478".to_owned(), true))
        );
        assert_eq!(
            parse_url("stun:127.0.0.1:3478"),
            Some(("127.0.0.1:3478".to_owned(), false))
        );
        assert_eq!(
            parse_url("stun:stun.example.com"),
            Some(("stun.example.com:3478".to_owned(), false))
        );
        assert_eq!(parse_url("turn:turn.example.com:443?transport=tcp"), None);
        assert_eq!(parse_url("turns:turn.example.com:5349?transport=tcp"), None);
    }
}
