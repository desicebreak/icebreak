//! A call's media connection: this account's microphone out as Opus, and
//! everyone else's in, decoded per speaker for Icebreak to mix; and cameras
//! both ways (`call_video.rs`). It runs on a thread of its own with a small
//! runtime, as a Go Live stream does, over the same voice connection
//! (`voice_connection.rs`).

use std::{
    collections::{HashMap, HashSet, VecDeque},
    io,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc as channel,
    },
    time::Duration,
};

use anyhow::Result;

use serde_json::{Value, json};

use tokio::{
    sync::{mpsc, oneshot},
    time::{Instant, MissedTickBehavior},
};

use tokio_tungstenite::tungstenite::{Error as WebSocketError, error::ProtocolError};

use crate::{
    call_stats::{CallStats, PING_EVERY, Reported},
    call_video::{self, Camera, Receiving, VideoFrame},
    dave::Dave,
    opus, rtp,
    voice::{Connected, FRAME, Listener, MOVE_GRACE, Surplus},
    voice_connection::{Closed, Connection, Identity, lock, receive, send_json},
};

mod media;
mod new;
mod speaker;

use media::*;
use speaker::*;

/// The microphone's bit rate unless changed; it goes in stereo in Opus's
/// music mode, as songbird sent it when it ran calls.
const BITRATE: i32 = crate::voice::DEFAULT_BITRATE;

/// 20 ms of Opus silence, which Discord's clients send five of when they
/// stop talking.
const SILENCE: [u8; 3] = [0xf8, 0xff, 0xfe];

const SILENT_FRAMES: u8 = 5;

/// Op 5's flag for a microphone.
const MICROPHONE: u8 = 1;

/// The speaking flag of someone talking as a priority speaker: while they
/// talk, everyone else in the call plays quieter.
const PRIORITY: u64 = 4;

/// How loud everyone else plays under a priority speaker, 20 dB down, as
/// Discord's web client plays them.
const DUCKED: f32 = 0.1;

/// How often UDP carries a keepalive, so a quiet connection stays open
/// through NAT, as songbird, which ran calls before, sent one.
const KEEPALIVE: Duration = Duration::from_secs(5);

/// A speaker's audio starts playing once this many packets wait: 60 ms.
const START: usize = 3;

/// At most this many packets wait, 400 ms; beyond, the oldest go, so a
/// stall never turns into lasting delay.
const MOST: usize = 20;

/// A speaker missing this many packets in a row has stopped: 100 ms.
const GONE: u8 = 5;

/// A decoded frame quieter than this, in mean square of full scale, can be
/// skipped unheard: -50 dBFS. The end of a word, such as an "s" or a
/// vowel dying away, is often quieter than -40 dBFS, and skipping it cut
/// the word short.
const QUIET: f32 = 1e-5;

/// A frame skipped fades into the next over this many samples per channel,
/// 5 ms, so the skip doesn't click.
const SPLICE: usize = FRAME / 4;

/// At most this many datagrams waiting in the socket are read before a
/// tick plays: after a stall, several speakers' audio and a camera's video,
/// as they came.
const CATCH_UP: usize = 64;

/// And for at most this long, a tenth of a tick, so however much a packet
/// costs to read, the next tick's microphone isn't held up. What's left is
/// read between ticks.
const CATCH_UP_TIME: Duration = Duration::from_millis(2);

/// A speaker heard from no more in this long gives up their decoder.
const FORGET: Duration = Duration::from_secs(10);

/// A tick this late means the call stalled rather than woke late: its
/// schedule starts again from now instead of rushing out what it missed.
const STALLED: Duration = Duration::from_millis(100);

/// While a speaker's audio is dropped for one reason, it's logged again
/// after this many more packets: 10 s.
const STILL_DROPPING: u32 = 500;

/// The most SSRCs whose audio is dropped that a call keeps count of.
const MAX_DROPPED: usize = 64;

/// Recovery attempts before a call ends.
pub(crate) const RETRIES: u32 = 3;

/// How long a connection holds before its drop no longer counts with
/// those before.
pub(crate) const STEADY: Duration = Duration::from_secs(60);

/// How much longer each recovery attempt after the first waits.
pub(crate) const RECOVERY_WAIT: Duration = Duration::from_secs(1);

/// How often the call's audio is summed up in the log, at debug level.
const DIAGNOSE_EVERY: Duration = Duration::from_secs(5);

/// Ticks' lateness is counted in steps of this many microseconds, up to
/// 32 ms; the last step counts any later.
const LATE_STEP: u64 = 250;

const LATE_STEPS: usize = 128;

/// Ticks the microphone had no whole frame for are logged once, then every
/// this many, 5 s of them.
const SHORT_LOGGED: u32 = 250;

/// What the microphone sends: written by Icebreak, read every 20 ms.
pub(crate) struct Sending {
    pub buffer: Arc<Mutex<VecDeque<f32>>>,
    pub playing: Arc<AtomicBool>,
    /// Samples dropped from the buffer as too old, counted by its writer.
    pub dropped: Arc<AtomicU64>,
}

/// Orders for a running call.
pub(crate) enum Order {
    /// Connect to another voice server, as for another channel.
    Move(Identity, oneshot::Sender<Result<()>>),
    /// Send the camera's frames, or stop.
    Film(Option<Camera>),
    /// Ask for these people's cameras, at a quality from 0 to 100 and the
    /// pixels they show at; no others.
    Want(HashMap<u64, (u8, u32)>),
    Leave,
}

/// Starts a call on a thread of its own. The receiver says whether the
/// first connection succeeded.
pub(crate) fn start(
    identity: Identity,
    listener: Arc<dyn Listener>,
    sending: Arc<Mutex<Option<Sending>>>,
    video: channel::SyncSender<VideoFrame>,
    stats: Arc<CallStats>,
    connected: Arc<Connected>,
) -> Result<(mpsc::UnboundedSender<Order>, oneshot::Receiver<Result<()>>)> {
    let (orders, ordered) = mpsc::unbounded_channel();
    let (ready, first) = oneshot::channel();
    std::thread::Builder::new()
        .name("icebreak-discord-call".into())
        .spawn(move || {
            listener.on_call_thread();
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(error) => {
                    let _ = ready.send(Err(error.into()));
                    return;
                }
            };
            runtime.block_on(run(
                identity, listener, sending, video, stats, connected, ordered, ready,
            ));
        })?;
    Ok((orders, first))
}

/// Why the media loop stopped.
enum Ended {
    Left,
    Moved(Identity, oneshot::Sender<Result<()>>),
    Dropped(anyhow::Error),
}

#[allow(
    clippy::too_many_arguments,
    reason = "the call's parts, each its own, as it starts"
)]
async fn run(
    mut identity: Identity,
    listener: Arc<dyn Listener>,
    sending: Arc<Mutex<Option<Sending>>>,
    video: channel::SyncSender<VideoFrame>,
    stats: Arc<CallStats>,
    connected: Arc<Connected>,
    mut orders: mpsc::UnboundedReceiver<Order>,
    ready: oneshot::Sender<Result<()>>,
) {
    let mut connection = match Connection::open(&identity, codecs(), &[], true).await {
        Ok(connection) => {
            let _ = ready.send(Ok(()));
            connection
        }
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    let mut media = match Media::new(video, stats, connected) {
        Ok(media) => media,
        Err(error) => {
            listener.disconnected(&format!("{error:#}"));
            return;
        }
    };
    let mut attempts = 0;
    let mut interrupted = None;
    'call: loop {
        let up = std::time::Instant::now();
        let mut ended = match interrupted.take() {
            Some(ended) => ended,
            None => {
                media
                    .run(&mut connection, &listener, &sending, &mut orders)
                    .await
            }
        };
        // Disconnected from the call: kicked from voice, or moved to a
        // channel on another voice server, which Discord names just after.
        // The call waits a while for the move before it ends.
        if let Ended::Dropped(error) = &ended
            && closed(error) == Some(4014)
        {
            ended = tokio::select! {
                biased;
                order = media.wait_for_order(connection.video, &mut orders) => order,
                () = tokio::time::sleep(MOVE_GRACE) => {
                    orders.close();
                    listener.disconnected(&format!("{error:#}"));
                    Ended::Left
                }
            };
        }
        match ended {
            Ended::Left => {
                let _ = connection.ws.close(None).await;
                return;
            }
            Ended::Moved(to, reply) => {
                let _ = connection.ws.close(None).await;
                match Connection::open(&to, codecs(), &[], true).await {
                    Ok(moved) => {
                        connection = moved;
                        identity = to;
                        media.reset();
                        attempts = 0;
                        let _ = reply.send(Ok(()));
                    }
                    Err(error) => {
                        let reason = format!("{error:#}");
                        let _ = reply.send(Err(error));
                        listener.disconnected(&reason);
                        return;
                    }
                }
            }
            Ended::Dropped(error) => {
                if up.elapsed() >= STEADY {
                    attempts = 0;
                }
                if closed(&error) == Some(4006) || stops_recovery(&error) || attempts >= RETRIES {
                    listener.disconnected(&format!("{error:#}"));
                    return;
                }
                attempts += 1;
                tracing::info!(
                    error = format!("{error:#}"),
                    "the call's voice connection dropped"
                );
                let video = connection.video;
                let recover = async {
                    // The first try goes at once. Later tries give the server time.
                    tokio::time::sleep(RECOVERY_WAIT * (attempts - 1)).await;
                    let resume = match connection.resume(&identity).await {
                        Ok(()) => return Ok(None),
                        Err(resume) => resume,
                    };
                    if stops_recovery(&resume) {
                        return Err(resume);
                    }
                    tracing::info!(
                        error = format!("{resume:#}"),
                        "couldn't resume the call; connecting again"
                    );
                    loop {
                        let again = match Connection::open(&identity, codecs(), &[], true).await {
                            Ok(again) => return Ok(Some(again)),
                            Err(again) => again,
                        };
                        if attempts >= RETRIES || !retryable_open(&again) {
                            return Err(again);
                        }
                        tracing::info!(code = ?closed(&again), "retrying the call's voice connection");
                        attempts += 1;
                        tokio::time::sleep(RECOVERY_WAIT * (attempts - 1)).await;
                    }
                };
                let recovered = tokio::select! {
                    biased;
                    order = media.wait_for_order(video, &mut orders) => {
                        interrupted = Some(order);
                        continue 'call;
                    }
                    result = recover => result,
                };
                match recovered {
                    Ok(None) => {}
                    Ok(Some(again)) => {
                        connection = again;
                        media.reset();
                    }
                    Err(again) if closed(&again) == Some(4014) => {
                        interrupted = Some(Ended::Dropped(again));
                    }
                    Err(again) => {
                        listener.disconnected(&format!("{error:#}; then {again:#}"));
                        return;
                    }
                }
            }
        }
    }
}

/// Whether a tick reads another datagram waiting in the socket, having read
/// `read` in `taken`.
fn catches_up(read: usize, taken: Duration) -> bool {
    read < CATCH_UP && taken < CATCH_UP_TIME
}

/// Takes the next 20 ms of the microphone into `pcm`, interleaved stereo
/// as it waits, and says whether a whole frame waited; if not, it takes
/// nothing.
fn take_frame(buffer: &mut VecDeque<f32>, pcm: &mut [f32]) -> bool {
    if buffer.len() < pcm.len() {
        return false;
    }
    let length = pcm.len();
    for (out, sample) in pcm.iter_mut().zip(buffer.drain(..length)) {
        *out = sample;
    }
    true
}

/// The voice gateway's close code, when it closed with one.
pub(crate) fn closed(error: &anyhow::Error) -> Option<u16> {
    error
        .downcast_ref::<Closed>()
        .and_then(|closed| closed.code)
}

/// A kick, a terminal close or a rate limit ends recovery on this assignment.
pub(crate) fn stops_recovery(error: &anyhow::Error) -> bool {
    matches!(closed(error), Some(4004 | 4014 | 4021 | 4022))
        || matches!(websocket_error(error), Some(WebSocketError::Http(response)) if response.status().as_u16() == 429)
}

fn websocket_error(error: &anyhow::Error) -> Option<&WebSocketError> {
    error
        .downcast_ref()
        .or_else(|| error.downcast_ref::<Box<WebSocketError>>().map(Box::as_ref))
}

/// A new handshake is worth another try after a transport failure or a crash.
pub(crate) fn retryable_open(error: &anyhow::Error) -> bool {
    fn network(error: &io::Error) -> bool {
        use io::ErrorKind::*;
        // Winsock does not map WSAHOST_NOT_FOUND to an ErrorKind we retry.
        // DNS can briefly fail while the network comes back.
        if cfg!(windows) && error.raw_os_error() == Some(11001) {
            return true;
        }
        matches!(
            error.kind(),
            ConnectionRefused
                | ConnectionReset
                | ConnectionAborted
                | NotConnected
                | BrokenPipe
                | TimedOut
                | UnexpectedEof
                | HostUnreachable
                | NetworkUnreachable
        )
    }

    if let Some(closed) = error.downcast_ref::<Closed>() {
        return matches!(closed.code, None | Some(4015));
    }
    match websocket_error(error) {
        Some(WebSocketError::Io(error)) => network(error),
        Some(WebSocketError::Http(response)) => response.status().is_server_error(),
        Some(
            WebSocketError::ConnectionClosed
            | WebSocketError::Protocol(ProtocolError::ResetWithoutClosingHandshake),
        ) => true,
        Some(_) => false,
        None => {
            error.is::<tokio::time::error::Elapsed>() || error.downcast_ref().is_some_and(network)
        }
    }
}

#[cfg(test)]
mod tests;
