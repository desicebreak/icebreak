//! A room's sessions: opening one, and rejoining as a new participant when
//! the session can't be resumed, as LiveKit's own clients escalate.
//!
//! A full reconnect leaves what's left of the old session, joins the room
//! again with a new token, and, once the engine reads the new signal
//! connection, publishes every live track again. Tracks keep their handles:
//! each one's frames go to the new publisher from then on. Remote
//! participants keep theirs too, but every subscription is new.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use livekit_api::signal_client::{SignalClient, SignalEvents, SignalOptions};
use livekit_protocol as proto;
use tokio::sync::mpsc;
use tracing::{info, warn};

use crate::Error;
use crate::e2ee::Verdict;
use crate::net::IceServer;
use crate::peer::{Command, Peer, PeerEvent, Role};
use crate::room::{ConnectOptions, RoomEvent, Shared, lock};
use crate::signal::server_address;

/// A published track, audio or video, which a full reconnect publishes
/// again.
pub(crate) trait Republish: Send + Sync {
    /// Unpublished by its owner: nothing to publish again.
    fn unpublished(&self) -> bool;

    /// Publishes the track on a rejoined session, and sends its frames
    /// there from then on.
    fn republish<'a>(self: Arc<Self>, shared: &'a Arc<Shared>) -> Republishing<'a>;
}

/// [`Republish::republish`]'s future.
pub(crate) type Republishing<'a> = Pin<Box<dyn Future<Output = Result<(), Error>> + Send + 'a>>;

/// Where a full reconnect gets a token for the same room and identity.
/// Without one, it rejoins with the token the server last refreshed.
pub trait TokenSource: Send + Sync {
    fn token(&self) -> Pin<Box<dyn Future<Output = Result<String, Error>> + Send + '_>>;
}

/// The wait before each attempt to rejoin, after resuming gave up.
const REJOIN_ATTEMPTS: [Duration; 4] = [
    Duration::ZERO,
    Duration::from_secs(1),
    Duration::from_secs(3),
    Duration::from_secs(6),
];

/// The room across its sessions: the one now, and what outlives one.
pub(crate) struct Current {
    session: Mutex<Arc<Shared>>,
    /// Set by `Room::close`: the signal closing then isn't a fault.
    pub(crate) closed: Arc<AtomicBool>,
    /// The published tracks, which a full reconnect publishes again.
    tracks: Mutex<Vec<Weak<dyn Republish>>>,
    /// This participant's identity and the room's events, for what our own
    /// tracks report.
    identity: String,
    events: mpsc::UnboundedSender<RoomEvent>,
}

impl Current {
    pub(crate) fn new(
        shared: Arc<Shared>,
        closed: Arc<AtomicBool>,
        (identity, events): (String, mpsc::UnboundedSender<RoomEvent>),
    ) -> Self {
        Self {
            session: Mutex::new(shared),
            closed,
            tracks: Mutex::default(),
            identity,
            events,
        }
    }

    /// Reports how one of our own tracks' frames encrypt.
    pub(crate) fn verdict(&self) -> Verdict {
        Verdict::new(self.identity.clone(), self.events.clone())
    }

    pub(crate) fn shared(&self) -> Arc<Shared> {
        Arc::clone(&lock(&self.session))
    }

    pub(crate) fn closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }

    pub(crate) fn add_track(&self, track: Weak<dyn Republish>) {
        let mut tracks = lock(&self.tracks);
        tracks.retain(|track| track.strong_count() > 0);
        tracks.push(track);
    }

    fn live_tracks(&self) -> Vec<Arc<dyn Republish>> {
        lock(&self.tracks)
            .iter()
            .filter_map(Weak::upgrade)
            .filter(|track| !track.unpublished())
            .collect()
    }
}

/// A session just joined: its shared half, the subscriber the engine owns,
/// who is in the room, and the streams the engine reads.
pub(crate) struct Opened {
    pub(crate) shared: Arc<Shared>,
    pub(crate) subscriber: Peer,
    pub(crate) local: proto::ParticipantInfo,
    pub(crate) others: Vec<proto::ParticipantInfo>,
    pub(crate) signal: SignalEvents,
    pub(crate) peers: mpsc::UnboundedReceiver<(Role, PeerEvent)>,
}

/// Joins the room `token` grants at `url` as a new participant.
pub(crate) async fn open(
    url: &str,
    token: &str,
    options: &ConnectOptions,
    closed: Arc<AtomicBool>,
) -> Result<Opened, Error> {
    let server = server_address(url).await?;
    let mut signal_options = SignalOptions::default();
    signal_options.auto_subscribe = options.auto_subscribe;
    // Two peer connections, publisher and subscriber: every LiveKit server
    // supports it. Single-PC mode needs the first offer in the join request.
    signal_options.single_peer_connection = false;
    let (signal, join, signal_events) =
        SignalClient::connect(url, token, signal_options, None).await?;
    let (peer_events, peers) = mpsc::unbounded_channel();
    let mut ice = join.ice_servers.clone();
    ice.extend(options.ice_servers.iter().map(IceServer::to_proto));
    let (connectivity, ice) = (options.connectivity, &ice);
    let publisher = Peer::start(
        Role::Publisher,
        server,
        connectivity,
        ice,
        peer_events.clone(),
    )
    .await?;
    let subscriber = Peer::start(Role::Subscriber, server, connectivity, ice, peer_events).await?;
    let local = join.participant.unwrap_or_default();
    if let Some(keys) = &options.encryption {
        keys.set_local_identity(&local.identity);
    }
    let shared = Arc::new(Shared::new(
        signal,
        publisher,
        options.auto_subscribe,
        closed,
    ));
    Ok(Opened {
        shared,
        subscriber,
        local,
        others: join.other_participants,
        signal: signal_events,
        peers,
    })
}

/// Leaves what's left of the current session and joins again, trying a few
/// times. The engine adopts the session returned, then [`republish`]es.
pub(crate) async fn rejoin(
    current: &Current,
    url: &str,
    options: &ConnectOptions,
) -> Result<Opened, String> {
    let old = current.shared();
    let refreshed = old.signal.token();
    old.signal.close().await;
    let _ = old.publisher.send(Command::Close).await;
    let mut failure = String::new();
    for (attempt, wait) in REJOIN_ATTEMPTS.into_iter().enumerate() {
        tokio::time::sleep(wait).await;
        if current.closed() {
            return Err("the room closed".to_owned());
        }
        let opened = async {
            let token = match &options.tokens {
                Some(tokens) => tokens.token().await?,
                None => refreshed.clone(),
            };
            open(url, &token, options, Arc::clone(&current.closed)).await
        };
        match opened.await {
            Ok(opened) => {
                info!(attempt, "rejoined the room");
                *lock(&current.session) = Arc::clone(&opened.shared);
                return Ok(opened);
            }
            Err(error) => {
                warn!(attempt, %error, "couldn't rejoin the room");
                failure = error.to_string();
            }
        }
    }
    Err(format!("couldn't rejoin the room: {failure}"))
}

/// Publishes every live track again on a rejoined session. Needs the
/// engine reading the session's signal, which brings the answers.
pub(crate) async fn republish(current: Arc<Current>, shared: Arc<Shared>) -> Result<(), String> {
    for track in current.live_tracks() {
        track
            .republish(&shared)
            .await
            .map_err(|error| format!("couldn't publish a track again: {error}"))?;
    }
    Ok(())
}
