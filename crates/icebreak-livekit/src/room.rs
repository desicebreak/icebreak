//! Joining a room, publishing, leaving.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use livekit_api::signal_client::SignalClient;
use livekit_protocol as proto;
use proto::signal_request::Message as Request;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;

use crate::Error;
use crate::audio::{AudioCodecs, Ropus};
use crate::e2ee::{EncryptionState, KeyRing};
use crate::engine::Engine;
use crate::local_video::{LocalVideoTrack, VideoPublishOptions, VideoRequests};
use crate::net::{Connectivity, IceServer};
use crate::peer::{Command, Peer, Role};
use crate::session::{self, Current, TokenSource};
use crate::signal::candidate_init;
use crate::track::{LocalAudioTrack, RemoteAudioTrack, TrackSource};
use crate::video::RemoteVideoTrack;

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
    /// Where rejoining after a failed resume gets a new token; without it,
    /// the token the server last refreshed.
    pub tokens: Option<Arc<dyn TokenSource>>,
}

impl Default for ConnectOptions {
    fn default() -> Self {
        Self {
            auto_subscribe: true,
            audio_codecs: Arc::new(Ropus),
            encryption: None,
            connectivity: Connectivity::default(),
            ice_servers: Vec::new(),
            tokens: None,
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
    /// Someone published a track, which comes as `TrackSubscribed` or
    /// `VideoSubscribed` once received. Their tracks come before their
    /// `ParticipantJoined`.
    TrackPublished {
        identity: String,
        sid: String,
        source: TrackSource,
    },
    /// A track was unpublished, or its participant left: each of theirs
    /// comes before their `ParticipantLeft`.
    TrackUnpublished {
        identity: String,
        sid: String,
    },
    /// A remote audio track is being received.
    TrackSubscribed {
        track: RemoteAudioTrack,
    },
    /// A remote video track is being received.
    VideoSubscribed {
        track: RemoteVideoTrack,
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
    /// How a participant's frames decrypt, or for our own identity,
    /// encrypt, on an encrypted room: reported by each track when it
    /// changes.
    EncryptionState {
        identity: String,
        state: EncryptionState,
    },
    /// The subscriber connection is up: remote media can flow.
    Connected,
    /// The signal connection or a peer connection broke, and the session
    /// is resuming: media may pause.
    Reconnecting,
    /// The session resumed, with the same participant, tracks and
    /// subscriptions; or, when it couldn't, the room was joined again as a
    /// new participant and every track published again (with new sids),
    /// after `TrackUnsubscribed` for every subscription, which come again.
    Reconnected,
    /// The room is over: the server ended it, or neither resuming nor
    /// rejoining worked.
    Disconnected {
        reason: String,
    },
}

impl std::fmt::Debug for RoomEvent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ParticipantJoined { identity } => write!(f, "ParticipantJoined({identity})"),
            Self::ParticipantLeft { identity } => write!(f, "ParticipantLeft({identity})"),
            Self::TrackPublished {
                identity,
                sid,
                source,
            } => write!(f, "TrackPublished({sid} {source:?} from {identity})"),
            Self::TrackUnpublished { identity, sid } => {
                write!(f, "TrackUnpublished({sid} from {identity})")
            }
            Self::TrackSubscribed { track } => {
                write!(
                    f,
                    "TrackSubscribed({} from {})",
                    track.sid(),
                    track.participant()
                )
            }
            Self::VideoSubscribed { track } => {
                write!(
                    f,
                    "VideoSubscribed({} from {})",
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
            Self::EncryptionState { identity, state } => {
                write!(f, "EncryptionState({state:?} for {identity})")
            }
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
    pub(crate) negotiation: tokio::sync::Mutex<()>,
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
    /// The tracks this side unsubscribed from, though it subscribes to
    /// everything, which resuming reports back.
    pub(crate) declined: Mutex<std::collections::HashSet<String>>,
    /// The video tracks published on this session, for what receivers ask.
    pub(crate) videos: crate::local_video::Videos,
    /// Set by [`Room::close`], for every session the room has: the signal
    /// closing then isn't a fault.
    closed: Arc<AtomicBool>,
}

/// One peer's local candidates: held until its first offer and answer,
/// then trickled as they come.
#[derive(Default)]
struct Trickles {
    ready: bool,
    waiting: Vec<str0m::Candidate>,
}

impl Shared {
    pub(crate) fn new(
        signal: SignalClient,
        publisher: Peer,
        auto_subscribe: bool,
        closed: Arc<AtomicBool>,
    ) -> Self {
        Self {
            signal: Arc::new(signal),
            publisher,
            negotiation: tokio::sync::Mutex::new(()),
            answer: Mutex::new(None),
            published: Mutex::new(HashMap::new()),
            trickles: Mutex::default(),
            offer_id: AtomicU32::new(0),
            subscriber_sdp: Mutex::new(None),
            tracks: Mutex::new(Vec::new()),
            auto_subscribe,
            declined: Mutex::default(),
            videos: crate::local_video::Videos::default(),
            closed,
        }
    }

    /// Publishes an audio track on this session: `AddTrack`, then an offer
    /// with its m-line. Returns the track's sid and m-line.
    pub(crate) async fn add_audio(
        &self,
        name: &str,
        source: TrackSource,
        muted: bool,
        stereo: bool,
        encrypted: bool,
    ) -> Result<(String, str0m::media::Mid), Error> {
        let cid = format!("IB_{}", uuid::Uuid::new_v4().simple());
        let (reply, published) = oneshot::channel();
        lock(&self.published).insert(cid.clone(), reply);
        self.signal
            .send(Request::AddTrack(proto::AddTrackRequest {
                cid: cid.clone(),
                name: name.to_owned(),
                r#type: proto::TrackType::Audio as i32,
                source: source.to_proto() as i32,
                muted,
                // `stereo` itself is deprecated for this.
                audio_features: if stereo {
                    vec![proto::AudioTrackFeature::TfStereo as i32]
                } else {
                    Vec::new()
                },
                // The offer carries plain Opus, without RED.
                disable_red: true,
                encryption: if encrypted {
                    proto::encryption::Type::Gcm as i32
                } else {
                    proto::encryption::Type::None as i32
                },
                ..Default::default()
            }))
            .await;
        let info = within(published).await?;
        let _negotiation = self.negotiation.lock().await;
        let (offer, mid) = self
            .publisher
            .ask(|reply| Command::OfferAudio {
                track_id: cid.clone(),
                stereo,
                reply,
            })
            .await?;
        self.negotiate(offer).await?;
        let sid = info.sid.clone();
        let published = proto::TrackPublishedResponse {
            cid,
            track: Some(info),
        };
        lock(&self.tracks).push((mid, published));
        Ok((sid, mid))
    }

    /// Who waits for the publisher to take the server's next answer.
    pub(crate) fn take_answer_waiter(&self) -> Option<oneshot::Sender<Result<(), Error>>> {
        lock(&self.answer).take()
    }

    /// Sends the publisher's offer and waits until the engine had the
    /// publisher take the answer. The caller holds the negotiation lock.
    pub(crate) async fn negotiate(&self, sdp: String) -> Result<(), Error> {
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
    current: Arc<Current>,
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
        let closed = Arc::new(AtomicBool::new(false));
        let opened = session::open(url, token, &options, Arc::clone(&closed)).await?;
        let identity = opened.local.identity.clone();
        let (events, receiver) = mpsc::unbounded_channel();
        let current = Arc::new(Current::new(
            Arc::clone(&opened.shared),
            closed,
            (identity.clone(), events.clone()),
        ));
        let engine = Engine::new(
            Arc::clone(&current),
            url.to_owned(),
            opened.subscriber,
            options.clone(),
            opened.local.sid,
            events,
        );
        let engine = tokio::spawn(engine.run(opened.others, opened.signal, opened.peers));
        Ok((
            Self {
                current,
                options,
                identity,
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
    /// never see it live. A `stereo` track is announced to LiveKit as stereo,
    /// and its m-line offers stereo Opus, for frames in two channels.
    pub async fn publish_audio(
        &self,
        name: &str,
        source: TrackSource,
        muted: bool,
        stereo: bool,
    ) -> Result<LocalAudioTrack, Error> {
        let shared = self.current.shared();
        let encrypted = self.options.encryption.is_some();
        let (sid, mid) = shared
            .add_audio(name, source, muted, stereo, encrypted)
            .await?;
        let track = LocalAudioTrack::new(
            name,
            (source, stereo),
            (sid, mid, shared),
            &self.current,
            &self.options,
            muted,
        );
        self.current.add_track(track.downgrade());
        Ok(track)
    }

    /// Publishes a video track, fed with [`LocalVideoTrack::send`], and
    /// what its receivers ask of the encoder.
    pub async fn publish_video(
        &self,
        options: VideoPublishOptions,
    ) -> Result<(LocalVideoTrack, VideoRequests), Error> {
        LocalVideoTrack::publish(&self.current, &self.options, options).await
    }

    /// Subscribes to a published track, or unsubscribes from it, by its
    /// sid. Every track is subscribed as it's published; one unsubscribed
    /// stays so across resuming, but not after joining again, when every
    /// track has a new sid.
    pub async fn set_subscribed(&self, sid: &str, subscribed: bool) {
        let shared = self.current.shared();
        {
            let mut declined = lock(&shared.declined);
            if subscribed {
                declined.remove(sid);
            } else {
                declined.insert(sid.to_owned());
            }
        }
        shared
            .signal
            .send(Request::Subscription(proto::UpdateSubscription {
                track_sids: vec![sid.to_owned()],
                subscribe: subscribed,
                participant_tracks: Vec::new(),
            }))
            .await;
    }

    /// Drops the signal connection as a network fault would, so the room
    /// resumes the session: for tests.
    #[doc(hidden)]
    pub async fn simulate_signal_loss(&self) {
        self.current.shared().signal.close().await;
    }

    /// Drops the signal connection and breaks the publisher's connection
    /// beyond an ICE restart, so resuming fails and the room joins again:
    /// for tests.
    #[doc(hidden)]
    pub async fn simulate_session_loss(&self) {
        let shared = self.current.shared();
        let _ = shared.publisher.send(Command::Close).await;
        shared.signal.close().await;
    }

    /// Leaves the room. Published tracks stop with it. Closing twice is fine.
    pub async fn close(&self) {
        self.current.closed.store(true, Ordering::Release);
        let shared = self.current.shared();
        shared
            .signal
            .send(Request::Leave(proto::LeaveRequest {
                reason: proto::DisconnectReason::ClientInitiated as i32,
                action: proto::leave_request::Action::Disconnect as i32,
                ..Default::default()
            }))
            .await;
        shared.signal.close().await;
        let _ = shared.publisher.send(Command::Close).await;
        // The engine owns the subscriber; stopping it closes that peer too.
        self.engine.abort();
    }
}

/// Waits for an answer from the server, for as long as it may take.
pub(crate) async fn within<T>(answer: oneshot::Receiver<T>) -> Result<T, Error> {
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
