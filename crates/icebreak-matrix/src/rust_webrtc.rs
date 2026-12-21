//! MatrixRTC media on the pure-Rust LiveKit engine (`icebreak-livekit`),
//! behind the default `matrix-rust-webrtc` feature: the transport calls run
//! on unless the build asks for libwebrtc's (`matrix-libwebrtc`).
//!
//! [`RustLiveKitTransport`] implements matrix-rust-rtc's `MediaTransport`
//! the way the vendored `LiveKitMediaTransport` does: the same token
//! exchange, connection key and participant identities, so a `CallEngine`
//! given it sees the same participants. Audio and video are published and
//! received, with LiveKit's frame encryption under MSC4195 keys
//! ([`msc4195_key_handler`]); published video is the program's own encodes
//! ([`video`]). See `docs/matrix/rust-webrtc.md`.

mod backend;
#[cfg(test)]
mod camera_tests;
mod keys;
#[cfg(test)]
mod link_tests;
mod remote;
#[cfg(test)]
mod send_tests;
mod sending;
#[cfg(all(test, target_os = "linux"))]
mod share_tests;
#[cfg(test)]
mod test_film;
#[cfg(test)]
mod tests;
mod tracks;
pub mod video;

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use icebreak_livekit::{
    ConnectOptions, EncryptionState, Room, RoomEvent, RoomEvents, TokenSource, TrackSource,
};
use matrix_rtc_core::{JoinedMembership, RtcIdentityMapper, RtcTransport};
use matrix_rtc_livekit::identity::pseudonymous_identity;
use matrix_rtc_livekit::token::{MemberClaims, SfuToken, get_legacy_token, get_token};
use matrix_rtc_livekit::{OpenIdTokenSource, TokenEndpoint};
use matrix_rtc_media::{
    ConnectionContext, ConnectionEvent, FrameEncryptionState, LocalTrackHandle, MediaStreamKind,
    MediaTransport, PublishOptions, RemoteTrackHandle, ResolvedConstraints, SpeakingParticipant,
    StreamDemand, TransportConnection, TransportError,
};

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

pub use backend::RustBackend;
pub use keys::msc4195_key_handler;
pub use remote::Remote;
use remote::RustRemoteVideo;
use tracks::{RustLocalTrack, RustRemoteTrack};
use video::VideoSources;

/// The MSC4195 LiveKit transport on the pure-Rust engine.
pub struct RustLiveKitTransport {
    http: reqwest::Client,
    token_source: Arc<dyn OpenIdTokenSource>,
    /// Must be the one the core's encryption manager uses, as for the
    /// libwebrtc transport: identities that differ silence everyone.
    identity_mapper: RtcIdentityMapper,
    token_endpoint: TokenEndpoint,
    options: ConnectOptions,
    remote: Remote,
    sources: VideoSources,
}

impl RustLiveKitTransport {
    pub fn new(http: reqwest::Client, token_source: Arc<dyn OpenIdTokenSource>) -> Self {
        Self {
            http,
            token_source,
            identity_mapper: Arc::new(pseudonymous_identity),
            token_endpoint: TokenEndpoint::default(),
            options: ConnectOptions::default(),
            remote: Remote::default(),
            sources: VideoSources::default(),
        }
    }

    /// Where the camera and screen share it publishes come from.
    pub fn with_video_sources(mut self, sources: VideoSources) -> Self {
        self.sources = sources;
        self
    }

    /// Where received cameras and screen shares go, for the program to show,
    /// and who is in the room.
    pub fn with_remote(mut self, remote: Remote) -> Self {
        self.remote = remote;
        self
    }

    pub fn with_identity_mapper(mut self, identity_mapper: RtcIdentityMapper) -> Self {
        self.identity_mapper = identity_mapper;
        self
    }

    pub fn with_token_endpoint(mut self, token_endpoint: TokenEndpoint) -> Self {
        self.token_endpoint = token_endpoint;
        self
    }

    /// The engine's options: the Opus implementation, auto-subscribe, and
    /// the key ring that encrypts media, shared with [`msc4195_key_handler`].
    pub fn with_options(mut self, options: ConnectOptions) -> Self {
        self.options = options;
        self
    }

    /// The token exchange for one connection, which rejoining uses again.
    fn tokens(&self, service_url: &str, ctx: &ConnectionContext) -> SfuTokens {
        SfuTokens {
            http: self.http.clone(),
            token_source: Arc::clone(&self.token_source),
            token_endpoint: self.token_endpoint,
            service_url: service_url.to_owned(),
            ctx: ctx.clone(),
        }
    }
}

/// SFU tokens for one slot, from the authorisation service the focus names,
/// in the dialect the call speaks: for joining, and for joining again when
/// the engine couldn't resume.
struct SfuTokens {
    http: reqwest::Client,
    token_source: Arc<dyn OpenIdTokenSource>,
    token_endpoint: TokenEndpoint,
    service_url: String,
    ctx: ConnectionContext,
}

impl SfuTokens {
    async fn fetch(&self) -> Result<SfuToken, String> {
        let openid = self
            .token_source
            .open_id_token()
            .await
            .map_err(|e| e.to_string())?;
        let (ctx, member) = (&self.ctx, &self.ctx.member);
        let token = match self.token_endpoint {
            TokenEndpoint::Msc4195 => {
                let claims = MemberClaims {
                    id: member.member_id.clone(),
                    claimed_user_id: member.user_id.clone(),
                    claimed_device_id: member.device_id.clone(),
                };
                get_token(
                    &self.http,
                    &self.service_url,
                    &ctx.room_id,
                    &ctx.slot_id,
                    &claims,
                    &openid,
                )
                .await
            }
            TokenEndpoint::LegacyElementCall => {
                get_legacy_token(
                    &self.http,
                    &self.service_url,
                    &ctx.room_id,
                    &member.device_id,
                    &openid,
                )
                .await
            }
        };
        token.map_err(|e| e.to_string())
    }
}

impl TokenSource for SfuTokens {
    fn token(
        &self,
    ) -> std::pin::Pin<Box<dyn Future<Output = Result<String, icebreak_livekit::Error>> + Send + '_>>
    {
        Box::pin(async move {
            self.fetch()
                .await
                .map(|token| token.jwt)
                .map_err(icebreak_livekit::Error::Token)
        })
    }
}

#[async_trait]
impl MediaTransport for RustLiveKitTransport {
    fn transport_type(&self) -> &'static str {
        "livekit"
    }

    fn connection_key(&self, transport: &RtcTransport) -> Option<String> {
        match transport {
            RtcTransport::LiveKit(livekit) => Some(livekit.livekit_service_url.clone()),
            RtcTransport::Unsupported(_) => None,
        }
    }

    fn remote_identity(&self, member: &JoinedMembership) -> Option<String> {
        // As the libwebrtc transport: the identity hashes the device that
        // sent the membership, and without one there's none to expect.
        let device_id = member.origin.sender_device_id()?;
        Some((self.identity_mapper)(
            &member.sender,
            device_id,
            &member.member_id,
        ))
    }

    async fn connect(
        &self,
        connection_key: &str,
        ctx: &ConnectionContext,
    ) -> Result<
        (
            Box<dyn TransportConnection>,
            UnboundedReceiver<ConnectionEvent>,
        ),
        TransportError,
    > {
        let tokens = self.tokens(connection_key, ctx);
        let token = tokens.fetch().await.map_err(TransportError::Connect)?;
        let options = ConnectOptions {
            tokens: Some(Arc::new(tokens)),
            ..self.options.clone()
        };
        let (room, events) = Room::connect(&token.url, &token.jwt, options)
            .await
            .map_err(|error| TransportError::Connect(error.to_string()))?;
        let room = Arc::new(room);
        let (sender, receiver) = unbounded_channel();
        tokio::spawn(translate(
            events,
            sender,
            (self.remote.clone(), Arc::clone(&room)),
        ));
        let connection = RustConnection {
            connection_key: connection_key.to_owned(),
            room,
            remote: self.remote.clone(),
            sources: self.sources.clone(),
        };
        Ok((Box::new(connection), receiver))
    }
}

/// One room on one focus.
struct RustConnection {
    connection_key: String,
    room: Arc<Room>,
    remote: Remote,
    sources: VideoSources,
}

#[async_trait]
impl TransportConnection for RustConnection {
    fn connection_key(&self) -> &str {
        &self.connection_key
    }

    async fn publish(
        &self,
        options: PublishOptions,
    ) -> Result<Arc<dyn LocalTrackHandle>, TransportError> {
        let (name, source) = match options.kind {
            MediaStreamKind::Microphone => ("microphone", TrackSource::Microphone),
            MediaStreamKind::ScreenShareAudio => {
                ("screen_share_audio", TrackSource::ScreenShareAudio)
            }
            MediaStreamKind::Camera | MediaStreamKind::ScreenShare => {
                return sending::publish(&self.room, &self.sources, &options).await;
            }
            MediaStreamKind::Data => {
                return Err(TransportError::Unsupported("data tracks".to_owned()));
            }
        };
        let stereo = options.audio.is_some_and(|audio| audio.num_channels == 2);
        let track = self
            .room
            .publish_audio(name, source, options.muted, stereo)
            .await
            .map_err(|error| TransportError::Closed(error.to_string()))?;
        Ok(Arc::new(RustLocalTrack::new(options.kind, track)))
    }

    /// A stream turned off is unsubscribed, and subscribed again when it's
    /// turned on; a video track's constraints choose its simulcast layer,
    /// or pause it.
    async fn apply_constraints(
        &self,
        identity: &str,
        kind: MediaStreamKind,
        resolved: ResolvedConstraints,
    ) -> Result<(), TransportError> {
        let wanted = resolved.demand != StreamDemand::Off;
        if let Some(sid) = self.remote.want(identity, kind, wanted) {
            tracing::debug!(identity, ?kind, sid, wanted, "subscription");
            self.room.set_subscribed(&sid, wanted).await;
        }
        if wanted {
            self.remote.constrain(identity, kind, resolved).await;
        }
        Ok(())
    }

    async fn close(&self) -> Result<(), TransportError> {
        self.room.close().await;
        Ok(())
    }
}

/// Notes `sid` as `key`'s track. One that replaces another reports the old
/// one removed first; false once the engine stopped listening.
fn replace(
    current: &mut HashMap<(String, MediaStreamKind), String>,
    sender: &UnboundedSender<ConnectionEvent>,
    key: (String, MediaStreamKind),
    sid: String,
) -> bool {
    let (identity, kind) = key.clone();
    if current.insert(key, sid).is_none() {
        return true;
    }
    sender
        .send(ConnectionEvent::TrackRemoved { identity, kind })
        .is_ok()
}

fn stream_kind(source: TrackSource) -> MediaStreamKind {
    match source {
        TrackSource::Camera => MediaStreamKind::Camera,
        TrackSource::ScreenShare => MediaStreamKind::ScreenShare,
        TrackSource::ScreenShareAudio => MediaStreamKind::ScreenShareAudio,
        TrackSource::Microphone | TrackSource::Unknown => MediaStreamKind::Microphone,
    }
}

/// Turns the room's events into the transport-neutral vocabulary.
async fn translate(
    mut events: RoomEvents,
    sender: UnboundedSender<ConnectionEvent>,
    (remote, room): (Remote, Arc<Room>),
) {
    // Each person's track of each kind. The engine keys streams by person
    // and kind, so a track published again (in stereo, say) replaces the
    // old one: the old one's removal goes first, and if the server only
    // reports it after the new one is subscribed, it's dropped as stale.
    let mut current: HashMap<(String, MediaStreamKind), String> = HashMap::new();
    while let Some(event) = events.recv().await {
        let event = match event {
            RoomEvent::ParticipantJoined { identity } => {
                remote.joined(&identity);
                ConnectionEvent::RemoteJoined { identity }
            }
            RoomEvent::ParticipantLeft { identity } => {
                remote.left(&identity);
                ConnectionEvent::RemoteLeft { identity }
            }
            RoomEvent::TrackPublished {
                identity,
                sid,
                source,
            } => {
                let kind = stream_kind(source);
                tracing::debug!(identity, ?kind, sid, "published");
                if remote.published(identity, kind, sid.clone()) {
                    room.set_subscribed(&sid, false).await;
                }
                continue;
            }
            RoomEvent::TrackUnpublished { identity, sid } => {
                remote.unpublished(&identity, &sid);
                continue;
            }
            RoomEvent::TrackSubscribed { track } => {
                let kind = stream_kind(track.source());
                // Subscribed before the server took the request not to.
                if remote.is_declined(track.participant(), kind) {
                    room.set_subscribed(track.sid(), false).await;
                    continue;
                }
                let (identity, sid) = (track.participant().to_owned(), track.sid().to_owned());
                let track: Arc<dyn RemoteTrackHandle> = Arc::new(RustRemoteTrack::new(kind, track));
                if !replace(&mut current, &sender, (identity.clone(), kind), sid) {
                    break;
                }
                ConnectionEvent::TrackAdded {
                    identity,
                    kind,
                    track,
                }
            }
            RoomEvent::VideoSubscribed { track } => {
                let kind = stream_kind(track.source());
                tracing::debug!(
                    identity = track.participant(),
                    ?kind,
                    sid = track.sid(),
                    "video subscribed"
                );
                if remote.is_declined(track.participant(), kind) {
                    room.set_subscribed(track.sid(), false).await;
                    continue;
                }
                let (identity, sid) = (track.participant().to_owned(), track.sid().to_owned());
                if !replace(&mut current, &sender, (identity.clone(), kind), sid) {
                    break;
                }
                remote.insert(identity.clone(), kind, track);
                ConnectionEvent::TrackAdded {
                    identity,
                    kind,
                    track: Arc::new(RustRemoteVideo { kind }),
                }
            }
            RoomEvent::TrackUnsubscribed { identity, sid } => {
                let Some(key) = current
                    .iter()
                    .find(|((who, _), current)| *who == identity && **current == sid)
                    .map(|(key, _)| key.clone())
                else {
                    continue;
                };
                current.remove(&key);
                remote.remove(&identity, key.1);
                ConnectionEvent::TrackRemoved {
                    identity,
                    kind: key.1,
                }
            }
            RoomEvent::TrackMuted {
                identity,
                source,
                muted,
                ..
            } => {
                let kind = stream_kind(source);
                if muted {
                    ConnectionEvent::TrackMuted { identity, kind }
                } else {
                    ConnectionEvent::TrackUnmuted { identity, kind }
                }
            }
            RoomEvent::ActiveSpeakers(speakers) => ConnectionEvent::ActiveSpeakers {
                speakers: speakers
                    .into_iter()
                    .map(|speaker| SpeakingParticipant {
                        identity: speaker.identity,
                        level: speaker.level,
                    })
                    .collect(),
            },
            // As libwebrtc's frame cryptor reports, which the call keeps
            // by member: frames that don't decrypt, and our own that don't
            // encrypt.
            RoomEvent::EncryptionState { identity, state } => {
                ConnectionEvent::EncryptionStateChanged {
                    identity,
                    state: match state {
                        EncryptionState::Ok => FrameEncryptionState::Ok,
                        EncryptionState::MissingKey => FrameEncryptionState::MissingKey,
                        EncryptionState::DecryptionFailed => FrameEncryptionState::DecryptionFailed,
                        EncryptionState::EncryptionFailed => FrameEncryptionState::EncryptionFailed,
                    },
                }
            }
            RoomEvent::Connected => continue,
            RoomEvent::Reconnecting => ConnectionEvent::Reconnecting,
            RoomEvent::Reconnected => ConnectionEvent::Reconnected,
            RoomEvent::Disconnected { reason } => ConnectionEvent::Closed { message: reason },
        };
        if sender.send(event).is_err() {
            break;
        }
    }
}
