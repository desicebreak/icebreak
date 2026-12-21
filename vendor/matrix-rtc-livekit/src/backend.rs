// Copyright 2026 Element Creations Ltd.
//
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Element-Commercial
// Please see LICENSE in the repository root for full details.

//! Icebreak patch: a [`Call`](crate::call::Call) on another media transport
//! than the libwebrtc one this crate brings.
//!
//! A [`MediaBackend`] set in `CallOptions::media_backend` builds the
//! transport and its key handler from what the call decides (HTTP client,
//! OpenID token source, identity mapper, token endpoint). Everything else
//! about the call, membership, keys and the media engine, stays as it is;
//! only the LiveKit-SDK accessors (`session`, `events`,
//! `publish_audio_track`) have nothing to offer such a call. Without the
//! `livekit` feature a backend is the only way a call connects.

use std::fmt::Debug;
use std::sync::Arc;

use async_trait::async_trait;
use matrix_rtc_core::RtcIdentityMapper;
use matrix_rtc_media::{
    LocalTrackHandle, MediaStreamKind, MediaTransport, PublishOptions, ResolvedConstraints,
    TransportConnection, TransportError,
};
use tokio::sync::Mutex;

#[cfg(feature = "livekit")]
use crate::session::LiveKitSession;
#[cfg(feature = "livekit")]
use crate::transport_impl::LiveKitTransportConnection;
use crate::{MediaKeyBridge, OpenIdTokenSource, TokenEndpoint};

/// Builds the media side of a call.
pub trait MediaBackend: Send + Sync + Debug {
    fn build(&self, setup: MediaSetup) -> ExternalMedia;
}

/// What the call decided, for the transport to agree with.
pub struct MediaSetup {
    /// For the token exchange with the authorisation service.
    pub http: reqwest::Client,
    pub token_source: Arc<dyn OpenIdTokenSource>,
    /// The one the encryption manager uses: identities that differ silence
    /// everyone.
    pub identity_mapper: RtcIdentityMapper,
    pub token_endpoint: TokenEndpoint,
    pub auto_subscribe: bool,
}

/// A transport, the key handler that feeds its frame encryption, and how
/// our frames move onto a rotated key.
pub struct ExternalMedia {
    pub transport: Arc<dyn MediaTransport>,
    pub keys: Arc<MediaKeyBridge>,
    pub set_local_key_index: Arc<dyn Fn(u8) + Send + Sync>,
}

/// The call's connection to its own focus.
#[derive(Clone)]
pub(crate) enum OwnConnection {
    #[cfg(feature = "livekit")]
    LiveKit(LiveKitTransportConnection),
    External {
        connection: SharedConnection,
        set_local_key_index: Arc<dyn Fn(u8) + Send + Sync>,
    },
}

impl OwnConnection {
    /// A handle for the media engine.
    pub(crate) fn boxed(&self) -> Box<dyn TransportConnection> {
        match self {
            #[cfg(feature = "livekit")]
            Self::LiveKit(connection) => Box::new(connection.clone()),
            Self::External { connection, .. } => Box::new(connection.clone()),
        }
    }

    pub(crate) fn set_local_key_index(&self, key_index: u8) {
        match self {
            #[cfg(feature = "livekit")]
            Self::LiveKit(connection) => connection.set_local_key_index(key_index),
            Self::External {
                set_local_key_index,
                ..
            } => set_local_key_index(key_index),
        }
    }

    /// The LiveKit-SDK connection's own re-keying after a republish; an
    /// external transport keeps its index across publications itself.
    pub(crate) fn reassert_local_key_index(&self) {
        #[cfg(feature = "livekit")]
        if let Self::LiveKit(connection) = self {
            connection.reassert_local_key_index();
        }
    }

    /// The LiveKit SDK's session.
    ///
    /// # Panics
    ///
    /// On a call joined with a [`MediaBackend`], which has none.
    #[cfg(feature = "livekit")]
    pub(crate) fn session(&self) -> &LiveKitSession {
        match self {
            Self::LiveKit(connection) => connection.session(),
            Self::External { .. } => {
                panic!("a call on an external media backend has no LiveKit SDK session")
            }
        }
    }

    pub(crate) async fn close(&self) -> Result<(), TransportError> {
        match self {
            #[cfg(feature = "livekit")]
            Self::LiveKit(connection) => connection.close().await,
            Self::External { connection, .. } => connection.close().await,
        }
    }
}

/// An external connection the call and the media engine both hold: the
/// engine publishes on it, and the call closes it, as the engine leaves an
/// adopted connection to whoever adopted it.
#[derive(Clone)]
pub(crate) struct SharedConnection {
    key: String,
    inner: Arc<Mutex<Box<dyn TransportConnection>>>,
}

impl SharedConnection {
    pub(crate) fn new(connection: Box<dyn TransportConnection>) -> Self {
        Self {
            key: connection.connection_key().to_owned(),
            inner: Arc::new(Mutex::new(connection)),
        }
    }
}

#[async_trait]
impl TransportConnection for SharedConnection {
    fn connection_key(&self) -> &str {
        &self.key
    }

    async fn publish(
        &self,
        options: PublishOptions,
    ) -> Result<Arc<dyn LocalTrackHandle>, TransportError> {
        self.inner.lock().await.publish(options).await
    }

    async fn apply_constraints(
        &self,
        identity: &str,
        kind: MediaStreamKind,
        resolved: ResolvedConstraints,
    ) -> Result<(), TransportError> {
        self.inner
            .lock()
            .await
            .apply_constraints(identity, kind, resolved)
            .await
    }

    async fn close(&self) -> Result<(), TransportError> {
        self.inner.lock().await.close().await
    }
}
