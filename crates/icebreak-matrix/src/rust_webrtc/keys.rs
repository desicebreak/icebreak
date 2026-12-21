//! MatrixRTC's media keys into the engine's [`KeyRing`].
//!
//! `matrix-rtc-media`'s [`MediaKeyHandler`] does the bookkeeping, as for the
//! libwebrtc transport; this is only its ring. MSC4195 keys are per
//! participant, imported as HKDF input under the pseudonymous identity, at
//! the `m.rtc.encryption_keys` index, which is a byte, so every index fits.

use std::sync::Arc;

use async_trait::async_trait;
use icebreak_livekit::KeyRing;
use matrix_rtc_media::keys::{FrameKeyRing, MediaKeyHandler};

/// A key handler that imports every signalled key into `keys`. Give the same
/// ring to the transport (`ConnectOptions::encryption`), and call
/// [`KeyRing::set_local_index`] from the handler's local-sender hook so our
/// frames switch to a rotated key.
pub fn msc4195_key_handler(keys: Arc<KeyRing>) -> MediaKeyHandler {
    MediaKeyHandler::with_ring(Arc::new(Ring(keys)))
}

struct Ring(Arc<KeyRing>);

#[async_trait]
impl FrameKeyRing for Ring {
    fn ring_size(&self) -> u16 {
        256
    }

    async fn set_key(&self, identity: &str, index: u8, key: Vec<u8>) -> bool {
        self.0.set_key(identity, index, &key);
        true
    }
}
