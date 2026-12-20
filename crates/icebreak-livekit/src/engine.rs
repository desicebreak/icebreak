//! The room's task: reads the signal connection and both peers, keeps the
//! participant list, and turns it all into [`RoomEvent`]s.

use std::collections::HashMap;
use std::sync::Arc;

use livekit_api::signal_client::{SignalEvent, SignalEvents};
use livekit_protocol as proto;
use proto::signal_request::Message as Request;
use proto::signal_response::Message as Response;
use str0m::media::{MediaKind, Mid};
use tokio::sync::mpsc;
use tracing::{debug, info, warn};

use crate::peer::{Command, Peer, PeerEvent, Role};
use crate::room::{ConnectOptions, RoomEvent, Shared, Speaker, lock};
use crate::signal::parse_candidate;
use crate::track::{Packets, RemoteAudioTrack, TrackSource};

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
}

/// A subscribed m-line and the track on it.
struct Subscribed {
    sid: String,
    identity: String,
    packets: Packets,
}

pub(crate) struct Engine {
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
        shared: Arc<Shared>,
        subscriber: Peer,
        options: ConnectOptions,
        local_sid: String,
        events: mpsc::UnboundedSender<RoomEvent>,
    ) -> Self {
        Self {
            shared,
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
        let reason = loop {
            tokio::select! {
                event = signal.recv() => match event {
                    Some(SignalEvent::Message(message)) => {
                        if let Some(reason) = self.signal(*message).await {
                            break reason;
                        }
                    }
                    Some(SignalEvent::Close(reason)) => break format!("signal closed: {reason}"),
                    None => break "signal closed".to_owned(),
                },
                Some((role, event)) = peers.recv() => match event {
                    PeerEvent::LocalCandidate(candidate) => {
                        self.shared.gathered(role, candidate).await;
                    }
                    event => self.peer(role, event),
                },
            }
        };
        info!(reason, "left the room");
        let _ = self.subscriber.send(Command::Close).await;
        self.emit(RoomEvent::Disconnected { reason });
    }

    fn emit(&self, event: RoomEvent) {
        let _ = self.events.send(event);
    }

    /// Handles one signal message; `Some` with a reason when the room ends.
    async fn signal(&mut self, message: Response) -> Option<String> {
        match message {
            Response::Offer(offer) => self.answer(offer).await,
            Response::Answer(answer) => match lock(&self.shared.answer).take() {
                Some(reply) => {
                    let _ = reply.send(answer.sdp);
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
                return Some(format!(
                    "the server ended the session ({:?})",
                    leave.reason()
                ));
            }
            Response::Mute(mute) => debug!(sid = mute.sid, muted = mute.muted, "server mute"),
            other => debug!(?other, "unhandled signal message"),
        }
        None
    }

    async fn answer(&self, offer: proto::SessionDescription) {
        debug!(id = offer.id, "subscriber offer");
        tracing::trace!(sdp = offer.sdp, "subscriber offer SDP");
        let sdp = offer.sdp;
        match self
            .subscriber
            .ask(|reply| Command::AcceptOffer { sdp, reply })
            .await
        {
            Ok(sdp) => {
                tracing::trace!(sdp, "subscriber answer SDP");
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

    fn update_participant(&mut self, info: proto::ParticipantInfo) {
        if info.sid == self.local_sid {
            return;
        }
        if info.state() == proto::participant_info::State::Disconnected {
            if let Some(gone) = self.participants.remove(&info.sid) {
                self.emit(RoomEvent::ParticipantLeft {
                    identity: gone.identity,
                });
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
                };
                (track.sid, state)
            })
            .collect();
        let identity = info.identity;
        match self.participants.get_mut(&info.sid) {
            Some(known) => {
                let mut events = Vec::new();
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

    fn peer(&mut self, role: Role, event: PeerEvent) {
        match (role, event) {
            (_, PeerEvent::LocalCandidate(_)) => {}
            (Role::Subscriber, PeerEvent::Connected) => self.emit(RoomEvent::Connected),
            (role, PeerEvent::Connected) => debug!(?role, "connected"),
            (role, PeerEvent::Disconnected) => warn!(?role, "peer connection lost"),
            (
                Role::Subscriber,
                PeerEvent::MediaAdded {
                    mid,
                    kind,
                    stream_id,
                    track_id,
                },
            ) => {
                self.unsubscribe(mid);
                if kind != MediaKind::Audio {
                    debug!(%mid, track_id, "video isn't received yet");
                    return;
                }
                // LiveKit's msid is `PA_participant|TR_track TR_track`.
                let sid = if track_id.starts_with("TR_") {
                    track_id
                } else {
                    stream_id.rsplit('|').next().unwrap_or_default().to_owned()
                };
                self.subscribe(mid, sid);
            }
            (Role::Subscriber, PeerEvent::MediaRemoved { mid }) => self.unsubscribe(mid),
            (Role::Subscriber, PeerEvent::Media { mid, data }) => {
                if let Some(subscribed) = self.subscribed.get(&mid) {
                    // A full queue means the decoder is behind: drop, as a
                    // network would.
                    let _ = subscribed.packets.try_send(data);
                }
            }
            (Role::Publisher, event) => debug!(?event, "publisher event"),
        }
    }

    fn subscribe(&mut self, mid: Mid, sid: String) {
        let owner = self
            .participants
            .values()
            .find(|participant| participant.tracks.contains_key(&sid));
        let Some(owner) = owner else {
            self.unresolved.push((mid, sid));
            return;
        };
        let identity = owner.identity.clone();
        let state = owner.tracks[&sid];
        let keys = if state.encrypted {
            self.options.encryption.clone()
        } else {
            None
        };
        let codecs = &*self.options.audio_codecs;
        match RemoteAudioTrack::start(sid.clone(), identity.clone(), state.source, codecs, keys) {
            Ok((track, packets)) => {
                self.subscribed.insert(
                    mid,
                    Subscribed {
                        sid,
                        identity,
                        packets,
                    },
                );
                self.emit(RoomEvent::TrackSubscribed { track });
            }
            Err(error) => warn!(%error, sid, "no decoder for a remote track"),
        }
    }

    fn unsubscribe(&mut self, mid: Mid) {
        self.unresolved.retain(|(unresolved, _)| *unresolved != mid);
        if let Some(gone) = self.subscribed.remove(&mid) {
            self.emit(RoomEvent::TrackUnsubscribed {
                identity: gone.identity,
                sid: gone.sid,
            });
        }
    }
}
