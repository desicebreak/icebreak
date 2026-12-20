//! MatrixRTC media on the pure-Rust LiveKit engine (`icebreak-livekit`),
//! behind the `matrix-rust-webrtc` feature, beside the libwebrtc transport
//! the calls use by default.
//!
//! [`RustLiveKitTransport`] implements matrix-rust-rtc's `MediaTransport`
//! the way the vendored `LiveKitMediaTransport` does: the same token
//! exchange, connection key and participant identities, so a `CallEngine`
//! given it sees the same participants. Audio is published and received, with
//! LiveKit's frame encryption under MSC4195 keys ([`msc4195_key_handler`]);
//! video waits for the hardware encoder ([`video`]). See
//! `docs/matrix/rust-webrtc.md`.

mod backend;
mod keys;
#[cfg(test)]
mod tests;
mod tracks;
pub mod video;

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use icebreak_livekit::{ConnectOptions, Room, RoomEvent, RoomEvents, TokenSource, TrackSource};
use matrix_rtc_core::{JoinedMembership, RtcIdentityMapper, RtcTransport};
use matrix_rtc_livekit::identity::pseudonymous_identity;
use matrix_rtc_livekit::token::{MemberClaims, SfuToken, get_legacy_token, get_token};
use matrix_rtc_livekit::{OpenIdTokenSource, TokenEndpoint};
use matrix_rtc_media::{
    ConnectionContext, ConnectionEvent, LocalTrackHandle, MediaStreamKind, MediaTransport,
    PublishOptions, ResolvedConstraints, SpeakingParticipant, TransportConnection, TransportError,
};

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

pub use backend::RustBackend;
pub use keys::msc4195_key_handler;
use tracks::{RustLocalTrack, RustRemoteTrack};

/// The MSC4195 LiveKit transport on the pure-Rust engine.
pub struct RustLiveKitTransport {
    http: reqwest::Client,
    token_source: Arc<dyn OpenIdTokenSource>,
    /// Must be the one the core's encryption manager uses, as for the
    /// libwebrtc transport: identities that differ silence everyone.
    identity_mapper: RtcIdentityMapper,
    token_endpoint: TokenEndpoint,
    options: ConnectOptions,
}

impl RustLiveKitTransport {
    pub fn new(http: reqwest::Client, token_source: Arc<dyn OpenIdTokenSource>) -> Self {
        Self {
            http,
            token_source,
            identity_mapper: Arc::new(pseudonymous_identity),
            token_endpoint: TokenEndpoint::default(),
            options: ConnectOptions::default(),
        }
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
        let (sender, receiver) = unbounded_channel();
        tokio::spawn(translate(events, sender));
        let connection = RustConnection {
            connection_key: connection_key.to_owned(),
            room: Arc::new(room),
        };
        Ok((Box::new(connection), receiver))
    }
}

/// One room on one focus.
struct RustConnection {
    connection_key: String,
    room: Arc<Room>,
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
                return Err(TransportError::Unsupported(
                    "video needs the hardware encoder, which isn't connected yet".to_owned(),
                ));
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

    async fn apply_constraints(
        &self,
        _identity: &str,
        _kind: MediaStreamKind,
        _resolved: ResolvedConstraints,
    ) -> Result<(), TransportError> {
        // Constraints choose video layers; there is no video yet.
        Ok(())
    }

    async fn close(&self) -> Result<(), TransportError> {
        self.room.close().await;
        Ok(())
    }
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
async fn translate(mut events: RoomEvents, sender: UnboundedSender<ConnectionEvent>) {
    // Each person's track of each kind. The engine keys streams by person
    // and kind, so a track published again (in stereo, say) replaces the
    // old one: the old one's removal goes first, and if the server only
    // reports it after the new one is subscribed, it's dropped as stale.
    let mut current: HashMap<(String, MediaStreamKind), String> = HashMap::new();
    while let Some(event) = events.recv().await {
        let event = match event {
            RoomEvent::ParticipantJoined { identity } => ConnectionEvent::RemoteJoined { identity },
            RoomEvent::ParticipantLeft { identity } => ConnectionEvent::RemoteLeft { identity },
            RoomEvent::TrackSubscribed { track } => {
                let kind = stream_kind(track.source());
                let identity = track.participant().to_owned();
                let key = (identity.clone(), kind);
                if current.insert(key, track.sid().to_owned()).is_some() {
                    let replaced = ConnectionEvent::TrackRemoved {
                        identity: identity.clone(),
                        kind,
                    };
                    if sender.send(replaced).is_err() {
                        break;
                    }
                }
                ConnectionEvent::TrackAdded {
                    identity,
                    kind,
                    track: Arc::new(RustRemoteTrack::new(kind, track)),
                }
            }
            // The program doesn't show this engine's video yet.
            RoomEvent::VideoSubscribed { .. } => continue,
            RoomEvent::TrackUnsubscribed { identity, sid } => {
                let Some(key) = current
                    .iter()
                    .find(|((who, _), current)| *who == identity && **current == sid)
                    .map(|(key, _)| key.clone())
                else {
                    continue;
                };
                current.remove(&key);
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
