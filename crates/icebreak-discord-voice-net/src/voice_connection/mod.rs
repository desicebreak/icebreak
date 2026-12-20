//! A connection to a Discord voice server, as calls and Go Live streams both
//! make one: the voice gateway, version 8 as Discord's clients use it; UDP
//! with Discord's transport encryption; and DAVE for what's end-to-end
//! encrypted. `call_connection.rs` and `stream_connection.rs` run the media.

use std::{net::IpAddr, sync::Mutex, time::Duration};

use anyhow::{Context, Result, anyhow, bail};

use futures_util::{SinkExt, StreamExt};

use serde::Deserialize;

use serde_json::{Value, json};

use serenity_voice_model::{Event, serialize_binary_event};

use tokio::{
    net::{TcpStream, UdpSocket},
    time::timeout,
};

use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, tungstenite::Message};

use crate::{
    dave::{Dave, Out},
    rtp::{Codec, Transport, TransportMode},
    voice::VOICE_PRESENCE,
};

use icebreak_discord_proto::websocket;

mod connection;

/// The voice gateway version Discord's clients use, as Discord-video-stream
/// does.
const VERSION: u8 = 8;

pub(crate) const HANDSHAKE: Duration = Duration::from_secs(15);

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The voice gateway's address. A test server on this machine may give a
/// plain WebSocket address.
fn gateway_url(endpoint: &str) -> Result<reqwest::Url> {
    if let Some(local) = endpoint.strip_prefix("ws://") {
        let url = reqwest::Url::parse(&format!("ws://{local}/?v={VERSION}"))?;
        return match url.host() {
            Some(url::Host::Ipv4(ip)) if ip.is_loopback() => Ok(url),
            Some(url::Host::Domain("localhost")) => Ok(url),
            _ => bail!("Discord gave a voice server Icebreak won't connect to"),
        };
    }
    Ok(reqwest::Url::parse(&format!(
        "wss://{endpoint}/?v={VERSION}"
    ))?)
}

/// The heartbeat interval the voice server asks for, in milliseconds, held
/// to a sane range.
fn heartbeat(milliseconds: f64) -> Duration {
    icebreak_discord_proto::limits::sent_seconds(
        milliseconds / 1000.0,
        Duration::from_secs(1),
        Duration::from_secs(300),
    )
}

pub(crate) type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

pub(crate) async fn send_json(ws: &mut Socket, op: u8, data: Value) -> Result<()> {
    ws.send(Message::text(json!({"op": op, "d": data}).to_string()))
        .await?;
    Ok(())
}

async fn send_out(ws: &mut Socket, out: Vec<Out>) -> Result<()> {
    for out in out {
        let message = match out {
            Out::Json(event) => Message::text(serde_json::to_string(&event)?),
            Out::Binary(event) => {
                Message::binary(serialize_binary_event(&event).map_err(|error| anyhow!("{error}"))?)
            }
        };
        ws.send(message).await?;
    }
    Ok(())
}

/// The voice gateway closed, with Discord's close code if it gave one:
/// 4014 means this account was disconnected from the call, 4006 that its
/// session is no longer valid.
#[derive(Debug)]
pub(crate) struct Closed {
    pub code: Option<u16>,
    pub reason: String,
}

impl std::fmt::Display for Closed {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.code {
            Some(code) => write!(
                formatter,
                "Discord closed the voice connection ({code}: {})",
                self.reason
            ),
            None => write!(formatter, "Discord closed the voice connection"),
        }
    }
}

impl std::error::Error for Closed {}

/// A message from the voice gateway: its op and data, or a DAVE event.
/// Who joined (11) and left (13) is both: DAVE needs it for its group, and
/// the call for who's in it.
pub(crate) enum Incoming {
    Json(u64, Value),
    Dave(Event),
    Roster(u64, Value, Event),
}

impl Incoming {
    fn text(op: u64, data: Value) -> Self {
        match dave_json(op, &data) {
            Some(event) if matches!(op, 11 | 13) => Self::Roster(op, data, event),
            Some(event) => Self::Dave(event),
            None => Self::Json(op, data),
        }
    }
}

/// The next message, noting its sequence number for heartbeats to
/// acknowledge: version 8 numbers JSON messages in `seq`, and binary ones in
/// their first two bytes.
pub(crate) async fn receive(ws: &mut Socket, seq: &mut Option<u64>) -> Result<Incoming> {
    loop {
        let Some(message) = ws.next().await else {
            return Err(Closed {
                code: None,
                reason: String::new(),
            }
            .into());
        };
        match message? {
            Message::Text(text) => {
                let value: Value = serde_json::from_str(&text)?;
                if let Some(number) = value["seq"].as_u64() {
                    *seq = Some(number);
                }
                let op = value["op"].as_u64().unwrap_or(u64::MAX);
                return Ok(Incoming::text(op, value["d"].clone()));
            }
            Message::Binary(bytes) => match binary(&bytes) {
                Ok((number, event)) => {
                    *seq = Some(number);
                    return Ok(Incoming::Dave(event));
                }
                Err(error) => tracing::debug!(%error, "unknown binary voice message"),
            },
            Message::Close(frame) => {
                return Err(Closed {
                    code: frame.as_ref().map(|frame| u16::from(frame.code)),
                    reason: frame
                        .map(|frame| frame.reason.to_string())
                        .unwrap_or_default(),
                }
                .into());
            }
            _ => {}
        }
    }
}

/// DAVE's JSON ops, and who's connected, as the voice model knows them.
/// Its parser for a whole message wants `op` first and nothing after `d`,
/// which version 8's `seq` breaks, so only the data goes through it.
fn dave_json(op: u64, data: &Value) -> Option<Event> {
    use serenity_voice_model::payload::{
        ClientDisconnect, ClientsConnect, DaveExecuteTransition, DavePrepareEpoch,
        DavePrepareTransition,
    };
    let event = match op {
        11 => ClientsConnect::deserialize(data).map(Event::from),
        13 => ClientDisconnect::deserialize(data).map(Event::from),
        21 => DavePrepareTransition::deserialize(data).map(Event::from),
        22 => DaveExecuteTransition::deserialize(data).map(Event::from),
        24 => DavePrepareEpoch::deserialize(data).map(Event::from),
        _ => return None,
    };
    event
        .inspect_err(|error| tracing::warn!(op, %error, "an unreadable voice gateway message"))
        .ok()
}

/// A binary DAVE message and its sequence number. Version 8 puts the number
/// before the opcode; the voice model reads from the opcode on.
fn binary(bytes: &[u8]) -> Result<(u64, Event)> {
    let Some((number, message)) = bytes.split_first_chunk::<2>() else {
        bail!("a binary voice message too short for its sequence number");
    };
    let event = serenity_voice_model::deserialize_binary_event(message)
        .map_err(|error| anyhow!("{error}"))?;
    Ok((u64::from(u16::from_be_bytes(*number)), event))
}

/// Waits after each of five discovery requests. The first retry comes sooner,
/// with the same five-second limit for a silent server.
const DISCOVERY_WAITS: [Duration; 5] = [
    Duration::from_millis(250),
    Duration::from_millis(1_000),
    Duration::from_millis(1_250),
    Duration::from_millis(1_250),
    Duration::from_millis(1_250),
];

const DISCOVERY_ASKS: usize = DISCOVERY_WAITS.len();

/// Discord's address discovery: the server tells the client its public
/// address and port, which it then selects the protocol with.
async fn discover(udp: &UdpSocket, ssrc: u32) -> Result<(IpAddr, u16)> {
    discover_waiting(udp, ssrc, DISCOVERY_WAITS).await
}

/// Asks up to [`DISCOVERY_ASKS`] times, with the given waits, and takes the first
/// answer it can read. Anything else that arrives is passed over, so a
/// stray packet can't end the connection either.
async fn discover_waiting(
    udp: &UdpSocket,
    ssrc: u32,
    waits: [Duration; DISCOVERY_ASKS],
) -> Result<(IpAddr, u16)> {
    let mut request = [0u8; 74];
    request[..2].copy_from_slice(&1u16.to_be_bytes());
    request[2..4].copy_from_slice(&70u16.to_be_bytes());
    request[4..8].copy_from_slice(&ssrc.to_be_bytes());
    // Room for any datagram: Windows fails a receive that doesn't fit.
    let mut answer = [0u8; 1500];
    let mut unreadable = None;
    for (index, wait) in waits.into_iter().enumerate() {
        let ask = index + 1;
        udp.send(&request)
            .await
            .context("couldn't send address discovery to the voice server")?;
        let next = tokio::time::Instant::now() + wait;
        loop {
            let length = match tokio::time::timeout_at(next, udp.recv(&mut answer)).await {
                Err(_) => break,
                Ok(Ok(length)) => length,
                // An ICMP "port unreachable" for an earlier packet, which
                // Windows hands to the next receive on the socket.
                Ok(Err(error))
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::ConnectionRefused
                    ) =>
                {
                    tracing::debug!(ask, %error, "address discovery: no answer yet");
                    continue;
                }
                Ok(Err(error)) => return Err(error.into()),
            };
            match discovered(&answer[..length]) {
                Ok(found) if ask == 1 => {
                    tracing::debug!("address discovery answered the first ask");
                    return Ok(found);
                }
                Ok(found) => {
                    tracing::info!(
                        "address discovery answered on attempt {ask} of {DISCOVERY_ASKS}"
                    );
                    return Ok(found);
                }
                Err(error) => {
                    tracing::debug!(ask, length, %error, "address discovery passed over a packet");
                    unreadable = Some(error);
                }
            }
        }
    }
    tracing::warn!(
        attempts = DISCOVERY_ASKS,
        "address discovery got no answer after {DISCOVERY_ASKS} attempts"
    );
    let seconds = waits.into_iter().sum::<Duration>().as_secs_f32();
    Err(match unreadable {
        Some(error) => error.context(format!(
            "the voice server's address discovery answer was malformed, after {DISCOVERY_ASKS} tries over {seconds} s"
        )),
        None => anyhow!(
            "the voice server didn't answer address discovery, asked {DISCOVERY_ASKS} times over {seconds} s"
        ),
    })
}

/// Before discovery, the packets Settings → Advanced → Network sends, if
/// it's on ([`icebreak_discord_proto::net`]); nothing otherwise.
async fn primed(udp: &UdpSocket) {
    if let Some(prime) = icebreak_discord_proto::net::prime_setting() {
        icebreak_discord_proto::net::prime(udp, &prime).await;
    }
}

/// The address and port in an address discovery answer.
fn discovered(answer: &[u8]) -> Result<(IpAddr, u16)> {
    let Some(answer) = answer.first_chunk::<74>() else {
        bail!("{} bytes, short of an answer's 74", answer.len());
    };
    if u16::from_be_bytes([answer[0], answer[1]]) != 2 {
        bail!("not an answer");
    }
    let address = &answer[8..72];
    let end = address
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(address.len());
    let ip = std::str::from_utf8(&address[..end])?.parse()?;
    Ok((ip, u16::from_be_bytes([answer[72], answer[73]])))
}

/// Who a connection identifies as, and with which server.
pub(crate) struct Identity {
    pub endpoint: String,
    /// A call's server, or its DM; a stream's RTC server.
    pub server_id: String,
    pub user_id: String,
    pub session_id: String,
    pub token: String,
    /// The video identify announces: a call's camera, or a stream's screen.
    pub streams: Value,
    /// This account, and the DAVE group's id, as far as it's known.
    pub user: u64,
    pub group: u64,
}

/// A connection after its handshake.
pub(crate) struct Connection {
    pub ws: Socket,
    _priority: Option<crate::voice_qos::Priority>,
    pub udp: UdpSocket,
    pub transport: Transport,
    pub dave: Dave,
    pub ssrc: u32,
    pub video: u32,
    pub rtx: u32,
    pub interval: Duration,
    /// The video codec Discord chose, if it said.
    pub codec: Option<Codec>,
    /// Gateway messages that arrived during the handshake.
    pub early: Vec<(u64, Value)>,
    /// The last sequence number the server sent, for heartbeats.
    pub seq: Option<u64>,
    /// Whether the last heartbeat is still waiting for its ACK (op 6).
    unanswered: bool,
}

#[cfg(test)]
mod tests;
