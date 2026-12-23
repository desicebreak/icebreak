//! Discord's main gateway, as a user client: identify, heartbeats, and
//! dispatched events. Voice media goes through the voice connection
//! (`voice_connection.rs`); this only carries the voice state and voice server
//! details it needs to connect.
//!
//! A lost connection resumes the session where it can, as Discord asks of
//! every client: Icebreak connects to the session's resume address, sends RESUME
//! with the last sequence number, and Discord replays what was missed. A new
//! IDENTIFY, which Discord limits, follows only when Discord won't resume,
//! and [`Reconnects`] spaces those out and caps them. Icebreak also keeps under
//! Discord's limit on what a connection sends, in the connection's own task,
//! so commands held back don't hold back the heartbeats.

use std::{
    collections::{HashMap, VecDeque},
    time::Duration,
};

use anyhow::{Context, Result, anyhow, bail};

use futures_util::{SinkExt, StreamExt};

use serde_json::{Value, json};

use tokio::{
    net::TcpStream,
    sync::mpsc,
    task::JoinHandle,
    time::{Instant, timeout},
};

use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream,
    tungstenite::{
        Message,
        client::IntoClientRequest,
        http::{HeaderValue, header},
        protocol::frame::coding::CloseCode,
    },
};

use icebreak_discord_proto::{client, event::Event, websocket};
use icebreak_model::link;

mod connection;
mod gateway_more;

use connection::*;
use gateway_more::*;

const URL: &str = "wss://gateway.discord.gg";

/// What the web client asks of the gateway: JSON, compressed as one zlib
/// stream for the whole connection.
const QUERY: &str = "/?encoding=json&v=9&compress=zlib-stream";

/// The capability bits the web client sends, as used by mautrix-discord.
const CAPABILITIES: u64 = 1734653;

const DISPATCH: u64 = 0;

const HEARTBEAT: u64 = 1;

const IDENTIFY: u64 = 2;

const PRESENCE_UPDATE: u64 = 3;

const VOICE_STATE_UPDATE: u64 = 4;

const RESUME: u64 = 6;

const RECONNECT: u64 = 7;

const REQUEST_GUILD_MEMBERS: u64 = 8;

const INVALID_SESSION: u64 = 9;

const HELLO: u64 = 10;

const HEARTBEAT_ACK: u64 = 11;

const STREAM_CREATE: u64 = 18;

const STREAM_DELETE: u64 = 19;

const STREAM_WATCH: u64 = 20;

const STREAM_SET_PAUSED: u64 = 22;

const REQUEST_SOUNDBOARD_SOUNDS: u64 = 31;

const GUILD_SUBSCRIPTIONS_BULK: u64 = 37;

const REQUEST_CHANNEL_INFO: u64 = 43;

/// Discord closed the gateway, with its close code.
#[derive(Debug)]
pub struct Closed {
    pub code: u16,
    pub reason: String,
}

impl Closed {
    /// Close codes after which reconnecting with the same token can't help.
    pub fn is_final(&self) -> bool {
        // Authentication failed, invalid shard, sharding required, invalid
        // API version, invalid intents, disallowed intents.
        matches!(self.code, 4004 | 4010 | 4011 | 4012 | 4013 | 4014)
    }
}

impl std::fmt::Display for Closed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Discord closed the gateway: {} {}",
            self.code, self.reason
        )
    }
}

impl std::error::Error for Closed {}

impl Closed {
    /// Close codes after which the session can't resume: an unknown sequence
    /// number, or a session that timed out.
    fn ends_session(&self) -> bool {
        self.is_final() || matches!(self.code, 4007 | 4009)
    }
}

/// Discord ended the session, so the next connection must identify again.
#[derive(Debug)]
pub struct Invalidated;

impl std::fmt::Display for Invalidated {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Discord ended the gateway session")
    }
}

impl std::error::Error for Invalidated {}

/// Discord allows 120 gateway commands a minute on a connection; Icebreak keeps
/// a margin for heartbeats.
const SEND_LIMIT: usize = 110;

const SEND_WINDOW: Duration = Duration::from_secs(60);

/// Discord allows 5 presence updates in 20 seconds, which the web client
/// keeps to.
const PRESENCE_LIMIT: usize = 5;

/// How long [`PRESENCE_LIMIT`] updates take: Discord's 20 seconds, or 300 ms
/// in unit tests and against the test server, which has no such limit, so
/// that tests changing the status don't wait out Discord's.
fn presence_window() -> Duration {
    if cfg!(test) || client::test_server().is_some() {
        Duration::from_millis(300)
    } else {
        Duration::from_secs(20)
    }
}

/// The longest Icebreak holds back member requests for a server when Discord
/// asks it to wait.
const MEMBERS_HELD: Duration = Duration::from_secs(5 * 60);

/// How many times a lost connection tries to resume before Icebreak identifies
/// again.
const RESUME_TRIES: u32 = 3;

/// A resume that didn't hold waits this long, doubled with each try so far,
/// and up to this long more, before the next.
#[cfg(not(test))]
const RESUME_WAIT: Duration = Duration::from_secs(1);

#[cfg(test)]
const RESUME_WAIT: Duration = Duration::from_millis(10);

/// How long opening a connection, Discord's HELLO, or sending may take before
/// Icebreak gives up on the connection.
#[cfg(not(test))]
const IO_TIMEOUT: Duration = Duration::from_secs(10);

#[cfg(test)]
const IO_TIMEOUT: Duration = Duration::from_millis(500);

/// How long the gateway has to answer the heartbeat sent when the network
/// changes, before the connection counts as lost.
#[cfg(not(test))]
const PROBE: Duration = Duration::from_secs(5);

#[cfg(test)]
const PROBE: Duration = Duration::from_millis(200);

/// How long a resume waits for a network to come back before it tries anyway,
/// and so lets the window say it is offline.
const HANDOVER: Duration = Duration::from_secs(30);

/// How long after the network comes back a new connection is tried, which lets
/// the device finish joining it.
/// The network a connection follows: the device's. A test has one of its own,
/// as tests run side by side.
fn device_link() -> link::Watch {
    #[cfg(test)]
    return tests::NETWORK.with(link::Signal::watch);
    #[cfg(not(test))]
    link::watch()
}

pub(crate) const SETTLE: Duration = Duration::from_secs(1);

/// The first wait before connecting again, which doubles with each session
/// that fails, up to [`LAST_RETRY`].
const FIRST_RETRY: Duration = Duration::from_secs(2);

const LAST_RETRY: Duration = Duration::from_secs(60);

/// A session up this long counts as working, and the wait starts over.
const STABLE: Duration = Duration::from_secs(60);

/// The most IDENTIFYs Icebreak sends in [`IDENTIFY_WINDOW`]. Discord flags
/// accounts that keep identifying, so Icebreak stops rather than go past this.
const IDENTIFY_LIMIT: usize = 10;

const IDENTIFY_WINDOW: Duration = Duration::from_secs(60 * 60);

/// Icebreak sent [`IDENTIFY_LIMIT`] IDENTIFYs within the hour, and stopped.
#[derive(Debug)]
pub struct TooManyIdentifies;

impl std::fmt::Display for TooManyIdentifies {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Icebreak started too many Discord gateway sessions within the hour")
    }
}

impl std::error::Error for TooManyIdentifies {}

/// When to connect again after a session ends, so a session that keeps
/// failing doesn't identify over and over.
pub struct Reconnects {
    /// The wait before the next connection, before its jitter.
    retry: Duration,
    /// When the IDENTIFYs of the last [`IDENTIFY_WINDOW`] went.
    identifies: VecDeque<Instant>,
}

impl Default for Reconnects {
    fn default() -> Self {
        Self {
            retry: FIRST_RETRY,
            identifies: VecDeque::new(),
        }
    }
}

impl Reconnects {
    /// The network changed, which earlier failures say nothing about: the
    /// waits start over. The IDENTIFYs still count.
    pub(crate) fn network_changed(&mut self) {
        self.retry = FIRST_RETRY;
    }

    /// Counts an IDENTIFY about to go, or refuses it past [`IDENTIFY_LIMIT`].
    fn identify(&mut self, now: Instant) -> Result<()> {
        while self
            .identifies
            .front()
            .is_some_and(|sent| now.duration_since(*sent) >= IDENTIFY_WINDOW)
        {
            self.identifies.pop_front();
        }
        if self.identifies.len() >= IDENTIFY_LIMIT {
            return Err(TooManyIdentifies.into());
        }
        self.identifies.push_back(now);
        Ok(())
    }

    /// How long to wait before connecting again, after a session that was up
    /// for `up`, or never connected, ended with `error`. Waits double until a
    /// session stays up for [`STABLE`], spread so clients don't return
    /// together.
    pub fn wait(&mut self, error: &anyhow::Error, up: Option<Duration>) -> Duration {
        if up.is_some_and(|up| up >= STABLE) {
            self.retry = FIRST_RETRY;
        }
        let mut wait = self.retry.mul_f64(rand::random_range(0.5..1.0));
        if error.downcast_ref::<Invalidated>().is_some() {
            // Discord asks for a random wait of one to five seconds after it
            // ends a session; longer when it keeps ending them.
            wait = wait.max(Duration::from_millis(rand::random_range(1_000..5_000)));
        }
        self.retry = (self.retry * 2).min(LAST_RETRY);
        wait
    }
}

/// A dispatched event, its name parsed once as it arrives.
pub struct Dispatch {
    pub event: Event,
    pub data: Value,
}

/// A command for the connection's task.
enum Command {
    Send(u64, Value),
    /// Close the connection, which ends the session.
    Close,
}

/// The gateway session. Its connection runs in a task of its own, which
/// keeps up the heartbeats and resumes a lost connection, while commands
/// wait their turn under Discord's send limit.
pub struct Gateway {
    commands: mpsc::UnboundedSender<Command>,
    /// Dispatched events, and last, the error that ended the session.
    events: mpsc::UnboundedReceiver<Result<Dispatch>>,
    task: JoinHandle<()>,
    /// Servers whose members Discord said Icebreak asked about too often, with
    /// when it may ask again.
    members_held: HashMap<String, Instant>,
    /// Discord's geographic ranking for this gateway session.
    voice_regions: Vec<String>,
    voice_ranking: Option<icebreak_discord_voice_net::voice_regions::Ranking>,
}

impl Drop for Gateway {
    fn drop(&mut self) {
        self.task.abort();
    }
}

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// Opens a gateway connection to `url`, as the web client does.
async fn open(url: &str) -> Result<Socket> {
    let mut request = url.into_client_request()?;
    let headers = request.headers_mut();
    headers.insert(
        header::USER_AGENT,
        HeaderValue::from_static(client::user_agent()),
    );
    headers.insert(
        header::ORIGIN,
        HeaderValue::from_static("https://discord.com"),
    );
    let (socket, _) = timeout(IO_TIMEOUT, websocket::connect(request))
        .await
        .context("Discord's gateway didn't answer")?
        .context("could not reach Discord's gateway")?;
    Ok(socket)
}

fn voice_state(
    guild_id: Option<&str>,
    channel_id: Option<&str>,
    self_mute: bool,
    self_deaf: bool,
    self_video: bool,
) -> Value {
    json!({
        "guild_id": guild_id,
        "channel_id": channel_id,
        "self_mute": self_mute,
        "self_deaf": self_deaf,
        "self_video": self_video,
    })
}

#[cfg(test)]
mod tests;
