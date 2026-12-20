//! The sockets one peer connection sends and receives on, and the local
//! candidates they make:
//!
//! - a UDP socket on the interface towards the server: the host candidate,
//!   and the server-reflexive one a STUN server reports;
//! - a relayed candidate from a TURN server, over that same socket;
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
use crate::turn::{self, Turn, TurnEvent};

/// Which ways a peer connection may reach the server. All of them by
/// default; turning some off tests the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Connectivity {
    /// UDP straight from this machine: the host candidate and its
    /// server-reflexive address.
    pub udp: bool,
    /// ICE over TCP, to the server's passive TCP candidates.
    pub tcp: bool,
    /// UDP through the TURN servers LiveKit names in the join response.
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

/// A STUN or TURN server: `stun:host[:port]` or
/// `turn:host[:port][?transport=udp]` URLs, with a TURN server's
/// credentials. TURN over TCP or TLS isn't supported yet.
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
    /// A writer per remote TCP candidate, by its address.
    tcp: HashMap<SocketAddr, mpsc::Sender<Vec<u8>>>,
    tcp_sender: mpsc::Sender<TcpReceived>,
    tcp_receiver: mpsc::Receiver<TcpReceived>,
    /// One STUN or TURN client per server.
    turns: Vec<Turn>,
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
        let turns = turn::resolve(ice_servers, host)
            .await
            .iter()
            .filter(|server| connectivity.udp || (connectivity.relay && server.turn.is_some()))
            .filter_map(|server| Turn::new(server, host))
            .collect();
        Ok(Self {
            udp,
            host,
            tcp_local,
            tcp: HashMap::new(),
            tcp_sender,
            tcp_receiver,
            turns,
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
            };
            match arrived {
                Arrived::Udp(Ok((length, source))) => self.arrived_udp(length, source),
                Arrived::Udp(Err(error)) => debug!(%error, "UDP receive failed"),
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

    fn arrived_udp(&mut self, length: usize, source: SocketAddr) {
        let now = Instant::now();
        let data = &self.buffer[..length];
        let Some(turn) = self.turns.iter_mut().find(|turn| turn.server() == source) else {
            if self.connectivity.udp {
                self.pending.push_back(NetEvent::Receive {
                    proto: Protocol::Udp,
                    source,
                    destination: self.host,
                    data: data.to_vec(),
                });
            }
            return;
        };
        turn.receive(now, data);
        self.flush_turns();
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
        // A link that failed or closed connects again.
        self.tcp.retain(|_, writer| !writer.is_closed());
        let writer = self.tcp.entry(destination).or_insert_with(|| {
            let (writer, frames) = mpsc::channel(TCP_QUEUE);
            tokio::spawn(tcp_link(destination, frames, self.tcp_sender.clone()));
            writer
        });
        if writer.try_send(contents.to_vec()).is_err() {
            trace!(%destination, "TCP queue full; frame dropped");
        }
    }

    /// Closes the ICE-TCP connections: after an ICE restart the server
    /// takes new credentials only on a new connection.
    pub(crate) fn restart_tcp(&mut self) {
        self.tcp.clear();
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
        for turn in &mut self.turns {
            while let Some((destination, data)) = turn.transmit() {
                if let Err(error) = self.udp.try_send_to(&data, destination) {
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
