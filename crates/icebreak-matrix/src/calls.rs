//! The checks a room passes before a call, and, with libwebrtc's engine,
//! the call experiment (`native`).

use anyhow::{Context, Result, ensure};
use matrix_sdk::Room;

// Its tone is the voice tests' other side, so tests build it too, with the
// LiveKit SDK as a dev-dependency.
#[cfg(any(test, feature = "matrix-libwebrtc"))]
#[cfg_attr(
    not(feature = "matrix-libwebrtc"),
    allow(dead_code, reason = "tests use only its tone")
)]
mod native;
#[cfg(any(test, feature = "matrix-libwebrtc"))]
pub(crate) use native::*;

pub(crate) async fn require_trusted_encrypted_room(room: &Room) -> Result<()> {
    ensure!(
        room.latest_encryption_state().await?.is_encrypted(),
        "Icebreak calls require an encrypted room; upgrade encryption explicitly first"
    );
    let client = room.client();
    ensure!(
        client.supports_sticky_events().await?,
        "This homeserver doesn't support sticky events (MSC4354), which Icebreak voice channels need. Ask its administrator to enable them (Synapse: experimental_features.msc4354_enabled), or use another homeserver."
    );
    let user = client.user_id().context("sign in before joining voice")?;
    let device = client.device_id().context("sign in before joining voice")?;
    let own = client.encryption().get_device(user, device).await?;
    ensure!(
        own.is_some_and(|device| device.is_verified_with_cross_signing()),
        "recover or verify this device before joining encrypted voice"
    );
    Ok(())
}

/// Exercises the call stack's public APIs, so the smoke test links it.
pub fn check_native_build() {
    let _ = matrix_rtc_livekit::CallOptions::default();
    #[cfg(feature = "matrix-libwebrtc")]
    native::check_libwebrtc();
}
