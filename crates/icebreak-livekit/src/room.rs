//! Joining a room, publishing, leaving.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use livekit_api::signal_client::{SignalClient, SignalOptions};
use livekit_protocol as proto;
use proto::signal_request::Message as Request;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;

use crate::Error;
use crate::audio::{AudioCodecs, Ropus};
use crate::e2ee::KeyRing;
use crate::engine::Engine;
use crate::net::{Connectivity, IceServer};
use crate::peer::{Command, Peer, Role};
use crate::signal::{candidate_init, server_address};
use crate::track::{LocalAudioTrack, RemoteAudioTrack, TrackSource};

/// How long the server gets to answer a request before the room gives up.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(10);

/// How to join.
#[derive(Clone)]
pub struct ConnectOptions {
    /// Receive everyone's tracks as they're published. Off only for a
    /// publish-only load generator.
    pub auto_subscribe: bool,
    /// The Opus implementation for sending and receiving audio.
    pub audio_codecs: Arc<dyn AudioCodecs>,
    /// Encrypt published frames and decrypt encrypted tracks with these
    /// keys, as LiveKit's E2EE does. `None` sends in the clear.
    pub encryption: Option<Arc<KeyRing>>,
    /// Which ways the peer connections may reach the server.
    pub connectivity: Connectivity,
    /// STUN and TURN servers to use besides those the server names.
    pub ice_servers: Vec<IceServer>,
}

impl Default for ConnectOptions {
    fn default() -> Self {
        Self {
            auto_subscribe: true,
            audio_codecs: Arc::new(Ropus),
            encryption: None,
            connectivity: Connectivity::default(),
            ice_servers: Vec::new(),
        }
    }
}

/// One speaking participant and how loud, as the server measures it.
#[derive(Clone, Debug, PartialEq)]
pub struct Speaker {
    pub identity: String,
    /// 0.0 silent to 1.0 loudest.
    pub level: f32,
}

/// What happens in a room, in the order the server says it.
pub enum RoomEvent {
    ParticipantJoined {
        identity: String,
    },
    ParticipantLeft {
        identity: String,
    },
    /// A remote audio track is being received.
    TrackSubscribed {
        track: RemoteAudioTrack,
    },
    TrackUnsubscribed {
        identity: String,
        sid: String,
    },
    TrackMuted {
        identity: String,
        sid: String,
        source: TrackSource,
        muted: bool,
    },
    ActiveSpeakers(Vec<Speaker>),
    /// The subscriber connection is up: remote media can flow.
    Connected,
    /// The signal connection or a peer connection broke, and the session
    /// is resuming: media may pause.
    Reconnecting,
    /// The session resumed: the same participant, tracks and subscriptions.
    Reconnected,
    /// The room is over: the server ended it, asked for a full reconnect,
    /// or resuming failed.
    Disconnected {
        reason: String,
    },
}

impl std::fmt::Debug for RoomEvent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ParticipantJoined { identity } => write!(f, "ParticipantJoined({identity})"),
            Self::ParticipantLeft { identity } => write!(f, "ParticipantLeft({identity})"),
            Self::TrackSubscribed { track } => {
                write!(
                    f,
                    "TrackSubscribed({} from {})",
                    track.sid(),
                    track.participant()
                )
            }
            Self::TrackUnsubscribed { identity, sid } => {
                write!(f, "TrackUnsubscribed({sid} from {identity})")
            }
            Self::TrackMuted {
                identity,
                sid,
                muted,
                ..
            } => {
                write!(f, "TrackMuted({sid} from {identity}: {muted})")
            }
            Self::ActiveSpeakers(speakers) => write!(f, "ActiveSpeakers({speakers:?})"),
            Self::Connected => f.write_str("Connected"),
            Self::Reconnecting => f.write_str("Reconnecting"),
            Self::Reconnected => f.write_str("Reconnected"),
            Self::Disconnected { reason } => write!(f, "Disconnected({reason})"),
        }
    }
}

/// What the room's handle, its tracks and its engine task share: the signal
/// connection and the publisher, which every publication renegotiates.
pub(crate) struct Shared {
    pub(crate) signal: Arc<SignalClient>,
    pub(crate) publisher: Peer,
    /// One publisher offer at a time.
    negotiation: tokio::sync::Mutex<()>,
    /// Waits for the publisher to take the server's answer to its offer.
    pub(crate) answer: Mutex<Option<oneshot::Sender<Result<(), Error>>>>,
    /// Waits for `TrackPublished`, by the track's `cid`.
    pub(crate) published: Mutex<HashMap<String, oneshot::Sender<proto::TrackInfo>>>,
    /// Each peer's gathered candidates, by role, until it has negotiated.
    trickles: Mutex<[Trickles; 2]>,
    offer_id: AtomicU32,
    /// The server's last subscriber offer and this side's answer, which
    /// resuming reports back.
    pub(crate) subscriber_sdp: Mutex<Option<(String, String)>>,
    /// What this side publishes, which resuming reports back.
    pub(crate) tracks: Mutex<Vec<(str0m::media::Mid, proto::TrackPublishedResponse)>>,
    pub(crate) auto_subscribe: bool,
    /// Set by [`Room::close`]: the signal closing then isn't a fault.
    closed: AtomicBool,
}

/// One peer's local candidates: held until its first offer and answer,
/// then trickled as they come.
#[derive(Default)]
struct Trickles {
    ready: bool,
    waiting: Vec<str0m::Candidate>,
}

impl Shared {
    /// Who waits for the publisher to take the server's next answer.
    pub(crate) fn take_answer_waiter(&self) -> Option<oneshot::Sender<Result<(), Error>>> {
        lock(&self.answer).take()
    }

    /// Sends the publisher's offer and waits until the engine had the
    /// publisher take the answer. The caller holds the negotiation lock.
    async fn negotiate(&self, sdp: String) -> Result<(), Error> {
        let (reply, answer) = oneshot::channel();
        *lock(&self.answer) = Some(reply);
        let id = self.offer_id.fetch_add(1, Ordering::Relaxed) + 1;
        self.signal
            .send(Request::Offer(proto::SessionDescription {
                r#type: "offer".to_owned(),
                sdp,
                id,
                mid_to_track_id: HashMap::new(),
            }))
            .await;
        within(answer).await??;
        self.negotiated(Role::Publisher).await;
        Ok(())
    }

    /// Trickles `candidate`, or holds it until `role`'s peer has negotiated.
    pub(crate) async fn gathered(&self, role: Role, candidate: str0m::Candidate) {
        {
            let mut trickles = lock(&self.trickles);
            let trickles = &mut trickles[role.index()];
            if !trickles.ready {
                trickles.waiting.push(candidate);
                return;
            }
        }
        self.trickle(role, &candidate).await;
    }

    /// `role`'s peer has offered and answered: trickles what it gathered.
    pub(crate) async fn negotiated(&self, role: Role) {
        let waiting = {
            let mut trickles = lock(&self.trickles);
            let trickles = &mut trickles[role.index()];
            trickles.ready = true;
            std::mem::take(&mut trickles.waiting)
        };
        for candidate in waiting {
            self.trickle(role, &candidate).await;
        }
    }

    async fn trickle(&self, role: Role, candidate: &str0m::Candidate) {
        let target = match role {
            Role::Publisher => proto::SignalTarget::Publisher,
            Role::Subscriber => proto::SignalTarget::Subscriber,
        };
        self.signal
            .send(Request::Trickle(proto::TrickleRequest {
                candidate_init: candidate_init(candidate),
                target: target as i32,
                r#final: false,
            }))
            .await;
    }

    /// Whether the publisher has negotiated, so has a connection to restart.
    pub(crate) fn has_published(&self) -> bool {
        lock(&self.trickles)[Role::Publisher.index()].ready
    }

    pub(crate) fn closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }

    /// Offers the publisher's new ICE credentials and applies the answer.
    pub(crate) async fn restart_ice(&self) -> Result<(), Error> {
        let _negotiation = self.negotiation.lock().await;
        let offer = self
            .publisher
            .ask(|reply| Command::IceRestart { reply })
            .await?;
        self.negotiate(offer).await
    }

    pub(crate) async fn set_muted(&self, sid: &str, muted: bool) {
        self.signal
            .send(Request::Mute(proto::MuteTrackRequest {
                sid: sid.to_owned(),
                muted,
            }))
            .await;
    }

    pub(crate) async fn unpublish(&self, mid: str0m::media::Mid) -> Result<(), Error> {
        let _negotiation = self.negotiation.lock().await;
        let offer = self
            .publisher
            .ask(|reply| Command::OfferStop { mid, reply })
            .await?;
        match offer {
            Some(sdp) => self.negotiate(sdp).await,
            None => Ok(()),
        }?;
        lock(&self.tracks).retain(|(published, _)| *published != mid);
        Ok(())
    }
}

/// A joined room.
pub struct Room {
    shared: Arc<Shared>,
    options: ConnectOptions,
    identity: String,
    engine: JoinHandle<()>,
}

/// A room's events, as [`RoomEvent`]s.
pub type RoomEvents = mpsc::UnboundedReceiver<RoomEvent>;

impl Room {
    /// Joins the room `token` grants at the LiveKit server `url`
    /// (`ws://` or `wss://`).
    pub async fn connect(
        url: &str,
        token: &str,
        options: ConnectOptions,
    ) -> Result<(Self, RoomEvents), Error> {
        let server = server_address(url).await?;
        let mut signal_options = SignalOptions::default();
        signal_options.auto_subscribe = options.auto_subscribe;
        // Two peer connections, publisher and subscriber: every LiveKit
        // server supports it. Single-PC mode needs the first offer in the
        // join request.
        signal_options.single_peer_connection = false;
        let (signal, join, signal_events) =
            SignalClient::connect(url, token, signal_options, None).await?;
        let (peer_events, peer_receiver) = mpsc::unbounded_channel();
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
        let subscriber =
            Peer::start(Role::Subscriber, server, connectivity, ice, peer_events).await?;
        let local = join.participant.unwrap_or_default();
        if let Some(keys) = &options.encryption {
            keys.set_local_identity(&local.identity);
        }
        let shared = Arc::new(Shared {
            signal: Arc::new(signal),
            publisher,
            negotiation: tokio::sync::Mutex::new(()),
            answer: Mutex::new(None),
            published: Mutex::new(HashMap::new()),
            trickles: Mutex::default(),
            offer_id: AtomicU32::new(0),
            subscriber_sdp: Mutex::new(None),
            tracks: Mutex::new(Vec::new()),
            auto_subscribe: options.auto_subscribe,
            closed: AtomicBool::new(false),
        });
        let (events, receiver) = mpsc::unbounded_channel();
        let engine = Engine::new(
            Arc::clone(&shared),
            subscriber,
            options.clone(),
            local.sid,
            events,
        );
        let engine =
            tokio::spawn(engine.run(join.other_participants, signal_events, peer_receiver));
        Ok((
            Self {
                shared,
                options,
                identity: local.identity,
                engine,
            },
            receiver,
        ))
    }

    /// This participant's identity, as the token named it.
    pub fn local_identity(&self) -> &str {
        &self.identity
    }

    /// Publishes an audio track, fed with [`LocalAudioTrack::capture`].
    /// Publishing `muted` announces the track muted from the start, so peers
    /// never see it live.
    pub async fn publish_audio(
        &self,
        name: &str,
        source: TrackSource,
        muted: bool,
    ) -> Result<LocalAudioTrack, Error> {
        let shared = &self.shared;
        let cid = format!("IB_{}", uuid::Uuid::new_v4().simple());
        let (reply, published) = oneshot::channel();
        lock(&shared.published).insert(cid.clone(), reply);
        shared
            .signal
            .send(Request::AddTrack(proto::AddTrackRequest {
                cid: cid.clone(),
                name: name.to_owned(),
                r#type: proto::TrackType::Audio as i32,
                source: source.to_proto() as i32,
                muted,
                // The offer carries plain Opus, without RED.
                disable_red: true,
                encryption: if self.options.encryption.is_some() {
                    proto::encryption::Type::Gcm as i32
                } else {
                    proto::encryption::Type::None as i32
                },
                ..Default::default()
            }))
            .await;
        let info = within(published).await?;
        let _negotiation = shared.negotiation.lock().await;
        let (offer, mid) = shared
            .publisher
            .ask(|reply| Command::OfferAudio {
                track_id: cid.clone(),
                reply,
            })
            .await?;
        shared.negotiate(offer).await?;
        let published = proto::TrackPublishedResponse {
            cid,
            track: Some(info.clone()),
        };
        lock(&shared.tracks).push((mid, published));
        Ok(LocalAudioTrack::new(
            info.sid,
            mid,
            Arc::clone(shared),
            shared.publisher.commands(),
            &self.options,
            muted,
        ))
    }

    /// Drops the signal connection as a network fault would, so the room
    /// resumes the session: for tests.
    #[doc(hidden)]
    pub async fn simulate_signal_loss(&self) {
        self.shared.signal.close().await;
    }

    /// Leaves the room. Published tracks stop with it. Closing twice is fine.
    pub async fn close(&self) {
        self.shared.closed.store(true, Ordering::Release);
        self.shared
            .signal
            .send(Request::Leave(proto::LeaveRequest {
                reason: proto::DisconnectReason::ClientInitiated as i32,
                action: proto::leave_request::Action::Disconnect as i32,
                ..Default::default()
            }))
            .await;
        self.shared.signal.close().await;
        let _ = self.shared.publisher.send(Command::Close).await;
        // The engine owns the subscriber; stopping it closes that peer too.
        self.engine.abort();
    }
}

/// Waits for an answer from the server, for as long as it may take.
async fn within<T>(answer: oneshot::Receiver<T>) -> Result<T, Error> {
    match tokio::time::timeout(ANSWER_TIMEOUT, answer).await {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(_)) => Err(Error::Closed),
        Err(_) => Err(Error::Protocol(
            "the server didn't answer in time".to_owned(),
        )),
    }
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}
