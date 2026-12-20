//! The pure-Rust engine as the vendored `Call`'s media backend.

use std::sync::Arc;

use icebreak_livekit::{ConnectOptions, KeyRing};
use matrix_rtc_livekit::backend::{ExternalMedia, MediaBackend, MediaSetup};

use super::video::VideoSources;
use super::{Remote, RustLiveKitTransport, msc4195_key_handler};

/// Gives a [`matrix_rtc_livekit::call::Call`] the pure-Rust transport: one
/// key ring encrypts our frames, decrypts everyone's, and takes the keys
/// MatrixRTC signals. What it receives from the others, their video and
/// who is in the room, goes to `remote`; the video it sends comes from
/// `sources`.
#[derive(Default)]
pub struct RustBackend {
    pub remote: Remote,
    pub sources: VideoSources,
}

impl std::fmt::Debug for RustBackend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RustBackend")
    }
}

impl MediaBackend for RustBackend {
    fn build(&self, setup: MediaSetup) -> ExternalMedia {
        let keys = Arc::new(KeyRing::default());
        let options = ConnectOptions {
            auto_subscribe: setup.auto_subscribe,
            encryption: Some(Arc::clone(&keys)),
            ..ConnectOptions::default()
        };
        let transport = RustLiveKitTransport::new(setup.http, setup.token_source)
            .with_identity_mapper(setup.identity_mapper)
            .with_token_endpoint(setup.token_endpoint)
            .with_options(options)
            .with_remote(self.remote.clone())
            .with_video_sources(self.sources.clone());
        ExternalMedia {
            transport: Arc::new(transport),
            keys: Arc::new(msc4195_key_handler(Arc::clone(&keys))),
            set_local_key_index: Arc::new(move |index| keys.set_local_index(index)),
        }
    }
}
