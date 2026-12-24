//! The sockets one peer connection sends and receives on, and the local
//! candidates they make:
//!
//! - a UDP socket on the interface towards the server: the host candidate,
//!   and the server-reflexive one a STUN server reports;
//! - a relayed candidate from a TURN server, over that same socket, or over
//!   TCP or TLS to the server where the join response offers it;
//! - an active ICE-TCP candidate (RFC 6544): a TCP connection, opened when
//!   ICE first checks a server's passive candidate, framed as RFC 4571 has it.
//!
//! str0m picks among them; this only routes each transmit by its protocol
//! and source, and hands what arrives back with where it arrived.

use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::time::{Duration, Instant};

use livekit_protocol as proto;
use str0m::Candidate;
use str0m::net::{Protocol, TcpType, Transmit};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, UdpSocket};
use tokio::sync::mpsc;
use tracing::{debug, trace};

use crate::Error;
use crate::signal::local_address_towards;
use crate::turn::{self, Transport, Turn, TurnEvent};
use crate::turn_link;

/// Which ways a peer connection may reach the server. All of them by
/// default; turning some off tests the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Connectivity {
    /// UDP straight from this machine: the host candidate and its
    /// server-reflexive address.
    pub udp: bool,
    /// ICE over TCP, to the server's passive TCP candidates.
    pub tcp: bool,
    /// The TURN servers LiveKit names in the join response, over UDP, TCP
    /// or TLS as each URL says.
    pub relay: bool,
}

impl Default for Connectivity {
    fn default() -> Self {
        Self {
            udp: true,
            tcp: true,
            relay: true,
        }
    }
}

/// A STUN or TURN server: `stun:host[:port]`,
/// `turn:host[:port][?transport=udp|tcp]` or `turns:host[:port]` (TLS) URLs,
/// with a TURN server's credentials.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IceServer {
    pub urls: Vec<String>,
    pub username: String,
    pub credential: String,
}

impl IceServer {
    pub(crate) fn to_proto(&self) -> proto::IceServer {
        proto::IceServer {
            urls: self.urls.clone(),
            username: self.username.clone(),
            credential: self.credential.clone(),
        }
    }
}

/// The port an active TCP candidate names: it connects from any (RFC 6544).
const ACTIVE_TCP_PORT: u16 = 9;
/// How long a TCP connection to a candidate may take to open.
const TCP_CONNECT: Duration = Duration::from_secs(5);
/// Frames waiting for one TCP connection.
const TCP_QUEUE: usize = 256;

/// Something that arrived for str0m, or a candidate gathered.
pub(crate) enum NetEvent {
    /// A UDP datagram stored in [`Net::buffer`] up to `len`.
    Udp {
        source: SocketAddr,
        destination: SocketAddr,
        len: usize,
    },
    Receive {
        proto: Protocol,
        source: SocketAddr,
        destination: SocketAddr,
        data: Vec<u8>,
    },
    Candidate(Candidate),
}

enum Arrived {
    Udp(std::io::Result<(usize, SocketAddr)>),
    Tcp(TcpReceived),
    Turn(turn_link::Received),
}

/// What a TCP connection's reader hands back.
struct TcpReceived {
    source: SocketAddr,
    data: Vec<u8>,
}

pub(crate) struct Net {
    udp: UdpSocket,
    host: SocketAddr,
    /// The address the active TCP candidate names.
    tcp_local: SocketAddr,
    /// A connection per remote TCP candidate, by its address.
    tcp: HashMap<SocketAddr, TcpLink>,
    tcp_sender: mpsc::Sender<TcpReceived>,
    tcp_receiver: mpsc::Receiver<TcpReceived>,
    /// One STUN or TURN client per server.
    turns: Vec<Turn>,
    /// The connection to each TCP or TLS server, beside its client.
    links: Vec<Option<mpsc::Sender<Vec<u8>>>>,
    turn_receiver: mpsc::Receiver<turn_link::Received>,
    connectivity: Connectivity,
    pending: VecDeque<NetEvent>,
    buffer: Vec<u8>,
}

impl Net {
    /// Opens the UDP socket on the interface towards `server` and queues
    /// the host candidates `connectivity` allows.
    pub(crate) async fn open(
        server: SocketAddr,
        connectivity: Connectivity,
        ice_servers: &[proto::IceServer],
    ) -> Result<Self, Error> {
        let udp = UdpSocket::bind(SocketAddr::new(local_address_towards(server)?, 0)).await?;
        let host = udp.local_addr()?;
        let tcp_local = SocketAddr::new(host.ip(), ACTIVE_TCP_PORT);
        let (tcp_sender, tcp_receiver) = mpsc::channel(TCP_QUEUE);
        let mut pending = VecDeque::new();
        if connectivity.udp {
            pending.push_back(NetEvent::Candidate(candidate(Candidate::host(
                host, "udp",
            ))?));
        }
        if connectivity.tcp {
            let active = Candidate::builder()
                .tcp()
                .host(tcp_local)
                .tcptype(TcpType::Active)
                .build();
            pending.push_back(NetEvent::Candidate(candidate(active)?));
        }
        let (turn_sender, turn_receiver) = mpsc::channel(turn_link::QUEUE);
        let (mut turns, mut links) = (Vec::new(), Vec::new());
        for server in turn::resolve(ice_servers, host).await {
            // STUN only finds the UDP socket's address; a TURN server over
            // UDP finds it too, but one over a stream only relays.
            let wanted = match (server.transport, &server.turn) {
                (_, None) => connectivity.udp,
                (Transport::Udp, Some(_)) => connectivity.udp || connectivity.relay,
                (Transport::Tcp | Transport::Tls, Some(_)) => connectivity.relay,
            };
            let Some(client) = wanted.then(|| Turn::new(&server, host)).flatten() else {
                continue;
            };
            let stream = match server.transport {
                Transport::Udp => None,
                Transport::Tcp => Some(turn_link::Stream::Tcp),
                Transport::Tls => Some(turn_link::Stream::Tls { name: server.host }),
            };
            let link = stream.map(|stream| {
                turn_link::open(server.address, stream, turns.len(), turn_sender.clone())
            });
            turns.push(client);
            links.push(link);
        }
        Ok(Self {
            udp,
            host,
            tcp_local,
            tcp: HashMap::new(),
            tcp_sender,
            tcp_receiver,
            turns,
            links,
            turn_receiver,
            connectivity,
            pending,
            buffer: vec![0; 2_048],
        })
    }

    /// Starts asking the ICE servers for candidates.
    pub(crate) fn start(&mut self, now: Instant) {
        for turn in &mut self.turns {
            turn.start(now);
        }
        self.flush_turns();
    }

    /// Borrows the datagram reported by the most recent [`NetEvent::Udp`].
    pub(crate) fn udp_bytes(&self, len: usize) -> &[u8] {
        &self.buffer[..len]
    }

    /// The next thing that arrived, or a candidate gathered. Cancel-safe:
    /// nothing in here awaits but the receives.
    pub(crate) async fn next(&mut self) -> NetEvent {
        loop {
            if let Some(event) = self.pending.pop_front() {
                return event;
            }
            let arrived = tokio::select! {
                received = self.udp.recv_from(&mut self.buffer) => Arrived::Udp(received),
                Some(received) = self.tcp_receiver.recv() => Arrived::Tcp(received),
                Some(received) = self.turn_receiver.recv() => Arrived::Turn(received),
            };
            match arrived {
                Arrived::Udp(Ok((length, source))) => {
                    if let Some(event) = self.arrived_udp(length, source) {
                        return event;
                    }
                }
                Arrived::Udp(Err(error)) => debug!(%error, "UDP receive failed"),
                Arrived::Turn(received) => {
                    self.turns[received.turn].receive(Instant::now(), &received.data);
                    self.flush_turns();
                }
                Arrived::Tcp(received) => {
                    return NetEvent::Receive {
                        proto: Protocol::Tcp,
                        source: received.source,
                        destination: self.tcp_local,
                        data: received.data,
                    };
                }
            }
        }
    }

    fn arrived_udp(&mut self, length: usize, source: SocketAddr) -> Option<NetEvent> {
        let now = Instant::now();
        let data = &self.buffer[..length];
        let Some(turn) = self
            .turns
            .iter_mut()
            .find(|turn| turn.transport() == Transport::Udp && turn.server() == source)
        else {
            return self.connectivity.udp.then_some(NetEvent::Udp {
                source,
                destination: self.host,
                len: length,
            });
        };
        turn.receive(now, data);
        self.flush_turns();
        None
    }

    /// Sends what str0m transmits the way its source names. A full socket
    /// buffer drops the datagram, as a congested network would.
    pub(crate) fn send(&mut self, transmit: Transmit) {
        if transmit.proto == Protocol::Tcp {
            self.send_tcp(transmit.destination, &transmit.contents);
            return;
        }
        if transmit.source == self.host {
            if let Err(error) = self
                .udp
                .try_send_to(&transmit.contents, transmit.destination)
            {
                trace!(%error, "UDP send failed");
            }
            return;
        }
        let now = Instant::now();
        let Some(turn) = self
            .turns
            .iter_mut()
            .find(|turn| turn.relayed() == Some(transmit.source))
        else {
            trace!(source = %transmit.source, "no socket for a transmit");
            return;
        };
        turn.send(now, transmit.destination, &transmit.contents);
        self.flush_turns();
    }

    fn send_tcp(&mut self, destination: SocketAddr, contents: &[u8]) {
        // LiveKit's TCP mux files a connection under the server's ufrag in
        // its first frame's binding request, and closes one that starts
        // otherwise. So a binding request for another ufrag, as after an
        // ICE restart, gets a connection of its own, as does one after the
        // last closed; anything else goes on the connection there is, or
        // nowhere: media still headed for the old pair would otherwise open
        // connections the server only closes.
        self.tcp.retain(|_, link| !link.writer.is_closed());
        let ufrag = server_ufrag(contents);
        let usable = match (self.tcp.get(&destination), ufrag) {
            (Some(link), Some(ufrag)) => link.ufrag == ufrag,
            (Some(_), None) => true,
            (None, _) => false,
        };
        if !usable {
            let Some(ufrag) = ufrag else {
                trace!(%destination, "no ICE-TCP connection; frame dropped");
                return;
            };
            debug!(%destination, ufrag = %String::from_utf8_lossy(ufrag), "opening an ICE-TCP connection");
            let (writer, frames) = mpsc::channel(TCP_QUEUE);
            tokio::spawn(tcp_link(destination, frames, self.tcp_sender.clone()));
            let link = TcpLink {
                ufrag: ufrag.to_vec(),
                writer,
            };
            // The connection it replaces closes as its writer goes.
            self.tcp.insert(destination, link);
        }
        if self.tcp[&destination]
            .writer
            .try_send(contents.to_vec())
            .is_err()
        {
            trace!(%destination, "TCP queue full; frame dropped");
        }
    }

    /// When the TURN clients next need a timeout.
    pub(crate) fn timeout(&mut self) -> Option<Instant> {
        self.turns.iter_mut().filter_map(Turn::timeout).min()
    }

    pub(crate) fn handle_timeout(&mut self, now: Instant) {
        for turn in &mut self.turns {
            turn.handle_timeout(now);
        }
        self.flush_turns();
    }

    /// Sends what the TURN clients wrote, and queues what they learned.
    fn flush_turns(&mut self) {
        for (turn, link) in self.turns.iter_mut().zip(&self.links) {
            while let Some((destination, data)) = turn.transmit() {
                let sent = match link {
                    Some(link) => link
                        .try_send(data.to_vec())
                        .map_err(|error| error.to_string()),
                    None => (self.udp.try_send_to(&data, destination))
                        .map(drop)
                        .map_err(|error| error.to_string()),
                };
                if let Err(error) = sent {
                    trace!(%error, "send to the TURN server failed");
                }
            }
            while let Some(event) = turn.event() {
                let event = match event {
                    TurnEvent::Reflexive(address)
                        if self.connectivity.udp && address != self.host =>
                    {
                        Candidate::server_reflexive(address, self.host, "udp")
                    }
                    TurnEvent::Relayed(address) if self.connectivity.relay => {
                        Candidate::relayed(address, self.host, "udp")
                    }
                    TurnEvent::Data { peer, data } => {
                        trace!(%peer, bytes = data.len(), "relayed data");
                        if let Some(relayed) = turn.relayed() {
                            self.pending.push_back(NetEvent::Receive {
                                proto: Protocol::Udp,
                                source: peer,
                                destination: relayed,
                                data,
                            });
                        }
                        continue;
                    }
                    _ => continue,
                };
                match event {
                    Ok(candidate) => self.pending.push_back(NetEvent::Candidate(candidate)),
                    Err(error) => debug!(%error, "gathered candidate refused"),
                }
            }
        }
    }
}

fn candidate<E: std::fmt::Display>(candidate: Result<Candidate, E>) -> Result<Candidate, Error> {
    candidate.map_err(|error| Error::Protocol(format!("local candidate: {error}")))
}

/// One TCP connection to a remote candidate: frames to it get RFC 4571's
/// length in front, and frames from it go back to the peer.
/// One ICE-TCP connection, and the server ufrag it's filed under.
struct TcpLink {
    ufrag: Vec<u8>,
    writer: mpsc::Sender<Vec<u8>>,
}

/// The server's ufrag a STUN binding request names, in its USERNAME
/// (`server:client`); `None` for anything else.
fn server_ufrag(packet: &[u8]) -> Option<&[u8]> {
    const USERNAME: u16 = 0x0006;
    if packet.len() < 20 || packet[..2] != [0x00, 0x01] {
        return None;
    }
    let length = usize::from(u16::from_be_bytes([packet[2], packet[3]]));
    let mut attributes = packet.get(20..20 + length)?;
    while attributes.len() >= 4 {
        let kind = u16::from_be_bytes([attributes[0], attributes[1]]);
        let size = usize::from(u16::from_be_bytes([attributes[2], attributes[3]]));
        let value = attributes.get(4..4 + size)?;
        if kind == USERNAME {
            return value.split(|byte| *byte == b':').next();
        }
        attributes = attributes.get((4 + size).next_multiple_of(4)..)?;
    }
    None
}

async fn tcp_link(
    remote: SocketAddr,
    mut frames: mpsc::Receiver<Vec<u8>>,
    received: mpsc::Sender<TcpReceived>,
) {
    let stream = match tokio::time::timeout(TCP_CONNECT, TcpStream::connect(remote)).await {
        Ok(Ok(stream)) => stream,
        Ok(Err(error)) => {
            debug!(%remote, %error, "ICE-TCP connection failed");
            return;
        }
        Err(_) => {
            debug!(%remote, "ICE-TCP connection timed out");
            return;
        }
    };
    let _ = stream.set_nodelay(true);
    debug!(%remote, "ICE-TCP connected");
    let (mut reader, mut writer) = stream.into_split();
    let read = async move {
        while let Ok(length) = reader.read_u16().await {
            let mut data = vec![0; usize::from(length)];
            if reader.read_exact(&mut data).await.is_err() {
                break;
            }
            let received_frame = TcpReceived {
                source: remote,
                data,
            };
            if received.send(received_frame).await.is_err() {
                break;
            }
        }
    };
    let write = async move {
        while let Some(frame) = frames.recv().await {
            let Ok(length) = u16::try_from(frame.len()) else {
                continue;
            };
            let mut framed = Vec::with_capacity(frame.len() + 2);
            framed.extend_from_slice(&length.to_be_bytes());
            framed.extend_from_slice(&frame);
            if writer.write_all(&framed).await.is_err() {
                break;
            }
        }
    };
    tokio::select! {
        () = read => {}
        () = write => {}
    }
    debug!(%remote, "ICE-TCP connection closed");
}

#[cfg(test)]
mod tests {
    use super::server_ufrag;

    /// A binding request: PRIORITY, then USERNAME `server:client`, padded.
    fn binding(kind: [u8; 2]) -> Vec<u8> {
        let mut attributes = vec![0x00, 0x24, 0x00, 0x04, 1, 2, 3, 4];
        attributes.extend([0x00, 0x06, 0x00, 0x0b]);
        attributes.extend(b"server:abcd\0");
        let mut packet = kind.to_vec();
        packet.extend((attributes.len() as u16).to_be_bytes());
        packet.extend([0x21, 0x12, 0xa4, 0x42]);
        packet.extend([7; 12]);
        packet.extend(attributes);
        packet
    }

    #[test]
    fn finds_the_server_ufrag_of_a_binding_request() {
        assert_eq!(server_ufrag(&binding([0x00, 0x01])), Some(&b"server"[..]));
        // A response, RTP, or a truncated request opens nothing.
        assert_eq!(server_ufrag(&binding([0x01, 0x01])), None);
        assert_eq!(server_ufrag(&[0x80, 0x6f, 0, 1]), None);
        assert_eq!(server_ufrag(&binding([0x00, 0x01])[..30]), None);
    }
}
