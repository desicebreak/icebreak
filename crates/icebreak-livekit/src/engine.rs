//! The room's task: reads the signal connection and both peers, keeps the
//! participant list, and turns it all into [`RoomEvent`]s.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use livekit_api::signal_client::{SignalEvent, SignalEvents};
use livekit_protocol as proto;
use proto::signal_request::Message as Request;
use proto::signal_response::Message as Response;
use str0m::media::{MediaKind, Mid};

mod subscriptions;
use subscriptions::Subscribed;
use tokio::sync::mpsc;
use tracing::{debug, info, warn};

use crate::peer::{Command, Peer, PeerEvent, Role};
use crate::resume::Resuming;
use crate::room::{ConnectOptions, RoomEvent, Shared, Speaker, lock};
use crate::session::{self, Current, Opened};
use crate::signal::parse_candidate;
use crate::track::TrackSource;

/// A remote participant, as far as the room needs one.
struct Participant {
    identity: String,
    /// Each published track, by sid.
    tracks: HashMap<String, TrackState>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct TrackState {
    source: TrackSource,
    muted: bool,
    /// Published with LiveKit's frame encryption.
    encrypted: bool,
    /// Stereo Opus: decoded in two channels.
    stereo: bool,
    kind: MediaKind,
}

/// How long a peer's ICE may stay disconnected before the session resumes.
/// ICE often recovers by itself, as when a candidate pair fails while
/// another is nominated; LiveKit's clients resume only once a connection
/// has failed.
const ICE_GRACE: Duration = Duration::from_secs(3);

/// What a signal message or a peer event asks of the room.
enum Next {
    Continue,
    /// Resume the session, for this reason.
    Resume(String),
    /// Join the room again as a new participant, for this reason.
    Rejoin(String),
    /// End the room, for this reason.
    End(String),
}

/// What a running recovery does, so its failure escalates rightly.
#[derive(Clone, Copy, Debug)]
enum Recovery {
    Resume,
    Republish,
}

pub(crate) struct Engine {
    current: Arc<Current>,
    url: String,
    /// The current session's.
    shared: Arc<Shared>,
    subscriber: Peer,
    options: ConnectOptions,
    local_sid: String,
    /// By participant sid.
    participants: HashMap<String, Participant>,
    subscribed: HashMap<Mid, Subscribed>,
    /// m-lines whose track's publisher the server hasn't announced yet.
    unresolved: Vec<(Mid, String)>,
    events: mpsc::UnboundedSender<RoomEvent>,
}

impl Engine {
    pub(crate) fn new(
        current: Arc<Current>,
        url: String,
        subscriber: Peer,
        options: ConnectOptions,
        local_sid: String,
        events: mpsc::UnboundedSender<RoomEvent>,
    ) -> Self {
        Self {
            shared: current.shared(),
            current,
            url,
            subscriber,
            options,
            local_sid,
            participants: HashMap::new(),
            subscribed: HashMap::new(),
            unresolved: Vec::new(),
            events,
        }
    }

    pub(crate) async fn run(
        mut self,
        others: Vec<proto::ParticipantInfo>,
        mut signal: SignalEvents,
        mut peers: mpsc::UnboundedReceiver<(Role, PeerEvent)>,
    ) {
        for participant in others {
            self.update_participant(participant);
        }
        let mut recovering: Option<(Recovery, Resuming)> = None;
        // Whether `Reconnecting` went out without `Reconnected` yet.
        let mut reconnecting = false;
        // Since when a peer's ICE has been disconnected, by role.
        let mut ice_lost: Option<(Role, tokio::time::Instant)> = None;
        let reason = loop {
            let next = tokio::select! {
                event = signal.recv() => match event {
                    Some(SignalEvent::Message(message)) => self.signal(*message).await,
                    Some(SignalEvent::Close(reason)) => Next::Resume(format!("signal closed: {reason}")),
                    None => Next::End("signal closed".to_owned()),
                },
                Some((role, event)) = peers.recv() => match event {
                    PeerEvent::LocalCandidate(candidate) => {
                        self.shared.gathered(role, candidate).await;
                        Next::Continue
                    }
                    PeerEvent::Disconnected => {
                        warn!(?role, "peer connection lost");
                        ice_lost.get_or_insert((role, tokio::time::Instant::now() + ICE_GRACE));
                        Next::Continue
                    }
                    event => self.peer(role, event),
                },
                () = async { tokio::time::sleep_until(ice_lost.expect("lost").1).await },
                    if ice_lost.is_some() =>
                {
                    let (role, _) = ice_lost.take().expect("lost");
                    let ice = match role {
                        Role::Publisher => self.shared.publisher.ice(),
                        Role::Subscriber => self.subscriber.ice(),
                    };
                    if *ice.borrow() {
                        debug!(?role, "ICE recovered by itself");
                        Next::Continue
                    } else {
                        Next::Resume(format!("the {role:?} connection lost ICE"))
                    }
                }
                outcome = async { recovering.as_mut().expect("recovering").1.outcome().await },
                    if recovering.is_some() =>
                {
                    let (recovery, _) = recovering.take().expect("recovering");
                    match (recovery, outcome) {
                        (_, Ok(())) => {
                            reconnecting = false;
                            self.emit(RoomEvent::Reconnected);
                            Next::Continue
                        }
                        (Recovery::Resume, Err(reason)) => Next::Rejoin(reason),
                        (Recovery::Republish, Err(reason)) => Next::End(reason),
                    }
                }
            };
            match next {
                Next::Continue => {}
                Next::End(reason) => break reason,
                Next::Resume(reason) | Next::Rejoin(reason) if self.current.closed() => {
                    break reason;
                }
                // A resume restarting the signal closes the old connection,
                // and the old session's last words don't matter while the
                // room publishes again.
                Next::Resume(_) if recovering.is_some() => {}
                Next::Resume(reason) => {
                    info!(reason, "resuming the session");
                    if !std::mem::replace(&mut reconnecting, true) {
                        self.emit(RoomEvent::Reconnecting);
                    }
                    recovering = Some((
                        Recovery::Resume,
                        Resuming::start(Arc::clone(&self.shared), self.subscriber.ice()),
                    ));
                }
                Next::Rejoin(reason) => {
                    info!(reason, "joining the room again");
                    drop(recovering.take());
                    if !std::mem::replace(&mut reconnecting, true) {
                        self.emit(RoomEvent::Reconnecting);
                    }
                    ice_lost = None;
                    // The old session's streams go with it.
                    match session::rejoin(&self.current, &self.url, &self.options).await {
                        Ok(opened) => {
                            (signal, peers) = self.adopt(opened).await;
                            let republishing = session::republish(
                                Arc::clone(&self.current),
                                Arc::clone(&self.shared),
                            );
                            recovering = Some((Recovery::Republish, Resuming::spawn(republishing)));
                        }
                        Err(reason) => break reason,
                    }
                }
            }
        };
        drop(recovering);
        info!(reason, "left the room");
        let _ = self.subscriber.send(Command::Close).await;
        self.emit(RoomEvent::Disconnected { reason });
    }

    /// Takes up a rejoined session: its peers, and who is in the room now.
    /// Every subscription ends; the new subscriber's offer brings them back.
    async fn adopt(
        &mut self,
        opened: Opened,
    ) -> (SignalEvents, mpsc::UnboundedReceiver<(Role, PeerEvent)>) {
        let _ = self.subscriber.send(Command::Close).await;
        self.shared = opened.shared;
        self.subscriber = opened.subscriber;
        self.local_sid = opened.local.sid;
        for (_, gone) in std::mem::take(&mut self.subscribed) {
            self.emit(RoomEvent::TrackUnsubscribed {
                identity: gone.identity,
                sid: gone.sid,
            });
        }
        self.unresolved.clear();
        let present: HashSet<&str> = opened.others.iter().map(|info| info.sid.as_str()).collect();
        let gone: Vec<String> = self
            .participants
            .keys()
            .filter(|sid| !present.contains(sid.as_str()))
            .cloned()
            .collect();
        for sid in gone {
            if let Some(gone) = self.participants.remove(&sid) {
                self.forget(gone);
            }
        }
        for participant in opened.others {
            self.update_participant(participant);
        }
        (opened.signal, opened.peers)
    }

    fn emit(&self, event: RoomEvent) {
        let _ = self.events.send(event);
    }

    /// Handles one signal message.
    async fn signal(&mut self, message: Response) -> Next {
        match message {
            Response::Offer(offer) => self.answer(offer).await,
            // The publisher takes the answer before any candidate the server
            // trickles after it: one taken first would go with the old
            // credentials of an ICE restart, and over TCP, where only this
            // side connects, nothing would be left to check.
            Response::Answer(answer) => match self.shared.take_answer_waiter() {
                Some(reply) => {
                    let sdp = answer.sdp;
                    let command = Command::AcceptAnswer { sdp, reply };
                    if let Err(error) = self.shared.publisher.send(command).await {
                        warn!(%error, "the publisher can't take the answer");
                    }
                }
                None => warn!("an answer no offer waits for"),
            },
            Response::Trickle(trickle) => self.trickle(&trickle).await,
            Response::TrackPublished(published) => {
                let reply = lock(&self.shared.published).remove(&published.cid);
                if let (Some(reply), Some(track)) = (reply, published.track) {
                    let _ = reply.send(track);
                }
            }
            Response::Update(update) => {
                for participant in update.participants {
                    self.update_participant(participant);
                }
            }
            Response::SpeakersChanged(changed) => {
                let speakers = changed
                    .speakers
                    .into_iter()
                    .filter(|speaker| speaker.active)
                    .filter_map(|speaker| {
                        let identity = self.participants.get(&speaker.sid)?.identity.clone();
                        Some(Speaker {
                            identity,
                            level: speaker.level,
                        })
                    })
                    .collect();
                self.emit(RoomEvent::ActiveSpeakers(speakers));
            }
            Response::Leave(leave) => {
                use proto::leave_request::Action;
                return match leave.action() {
                    Action::Resume => {
                        Next::Resume(format!("the server asked to resume ({:?})", leave.reason()))
                    }
                    Action::Reconnect => Next::Rejoin(format!(
                        "the server asked for a full reconnect ({:?})",
                        leave.reason()
                    )),
                    Action::Disconnect => Next::End(format!(
                        "the server ended the session ({:?})",
                        leave.reason()
                    )),
                };
            }
            Response::Mute(mute) => debug!(sid = mute.sid, muted = mute.muted, "server mute"),
            Response::SubscribedQualityUpdate(update) => {
                crate::local_video::qualities_wanted(&self.shared, &update);
            }
            // The signal client keeps the token itself; neither it nor the
            // room's TURN password belongs in a log.
            Response::RefreshToken(_) | Response::RoomUpdate(_) | Response::PongResp(_) => {}
            other => debug!(?other, "unhandled signal message"),
        }
        Next::Continue
    }

    async fn answer(&self, offer: proto::SessionDescription) {
        debug!(id = offer.id, "subscriber offer");
        tracing::trace!(sdp = offer.sdp, "subscriber offer SDP");
        let sdp = offer.sdp.clone();
        match self
            .subscriber
            .ask(|reply| Command::AcceptOffer { sdp, reply })
            .await
        {
            Ok(sdp) => {
                tracing::trace!(sdp, "subscriber answer SDP");
                *lock(&self.shared.subscriber_sdp) = Some((offer.sdp, sdp.clone()));
                self.shared
                    .signal
                    .send(Request::Answer(proto::SessionDescription {
                        r#type: "answer".to_owned(),
                        sdp,
                        id: offer.id,
                        mid_to_track_id: HashMap::new(),
                    }))
                    .await;
                self.shared.negotiated(Role::Subscriber).await;
            }
            Err(error) => warn!(%error, "couldn't answer the subscriber offer"),
        }
    }

    async fn trickle(&self, trickle: &proto::TrickleRequest) {
        debug!(target = ?trickle.target(), candidate = trickle.candidate_init, "remote candidate");
        let candidate = match parse_candidate(&trickle.candidate_init) {
            Ok(Some(candidate)) => candidate,
            Ok(None) => return,
            Err(error) => {
                debug!(%error, "ignored a candidate");
                return;
            }
        };
        let peer = if trickle.target() == proto::SignalTarget::Publisher {
            &self.shared.publisher
        } else {
            &self.subscriber
        };
        let _ = peer.send(Command::RemoteCandidate(candidate)).await;
    }

    /// Someone left: each of their tracks is unpublished, then they are.
    fn forget(&self, gone: Participant) {
        for sid in gone.tracks.into_keys() {
            self.emit(RoomEvent::TrackUnpublished {
                identity: gone.identity.clone(),
                sid,
            });
        }
        self.emit(RoomEvent::ParticipantLeft {
            identity: gone.identity,
        });
    }

    fn update_participant(&mut self, info: proto::ParticipantInfo) {
        if info.sid == self.local_sid {
            return;
        }
        if info.state() == proto::participant_info::State::Disconnected {
            if let Some(gone) = self.participants.remove(&info.sid) {
                self.forget(gone);
            }
            return;
        }
        let tracks: HashMap<String, TrackState> = info
            .tracks
            .into_iter()
            .map(|track| {
                let state = TrackState {
                    source: TrackSource::from_proto(track.source()),
                    muted: track.muted,
                    encrypted: track.encryption() != proto::encryption::Type::None,
                    stereo: track
                        .audio_features
                        .contains(&(proto::AudioTrackFeature::TfStereo as i32)),
                    kind: if track.r#type() == proto::TrackType::Video {
                        MediaKind::Video
                    } else {
                        MediaKind::Audio
                    },
                };
                (track.sid, state)
            })
            .collect();
        let identity = info.identity;
        let published = |tracks: &HashMap<String, TrackState>, known: Option<&Participant>| {
            tracks
                .iter()
                .filter(|(sid, _)| known.is_none_or(|known| !known.tracks.contains_key(*sid)))
                .map(|(sid, state)| RoomEvent::TrackPublished {
                    identity: identity.clone(),
                    sid: sid.clone(),
                    source: state.source,
                })
                .collect::<Vec<_>>()
        };
        match self.participants.get_mut(&info.sid) {
            Some(known) => {
                let mut events = published(&tracks, Some(known));
                events.extend(
                    known
                        .tracks
                        .keys()
                        .filter(|sid| !tracks.contains_key(*sid))
                        .map(|sid| RoomEvent::TrackUnpublished {
                            identity: identity.clone(),
                            sid: sid.clone(),
                        }),
                );
                for (sid, state) in &tracks {
                    if known
                        .tracks
                        .get(sid)
                        .is_some_and(|was| was.muted != state.muted)
                    {
                        events.push(RoomEvent::TrackMuted {
                            identity: identity.clone(),
                            sid: sid.clone(),
                            source: state.source,
                            muted: state.muted,
                        });
                    }
                }
                known.tracks = tracks;
                for event in events {
                    self.emit(event);
                }
            }
            None => {
                for event in published(&tracks, None) {
                    self.emit(event);
                }
                self.emit(RoomEvent::ParticipantJoined {
                    identity: identity.clone(),
                });
                self.participants
                    .insert(info.sid, Participant { identity, tracks });
            }
        }
        for (mid, sid) in std::mem::take(&mut self.unresolved) {
            self.subscribe(mid, sid);
        }
    }
}
