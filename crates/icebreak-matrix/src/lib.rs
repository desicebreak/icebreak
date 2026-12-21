//! Matrix: sign-in and the session store, encrypted rooms and their timelines,
//! and MatrixRTC calls over LiveKit. A program registers
//! [`chat::MatrixNetwork`], whose session opens the account with
//! [`chat::open`] and runs the [`chat::Matrix`] it connects; the voice thread
//! joins its calls through [`voice::call`].
// Matrix sync's encrypted-event futures exceed rustc's default trait depth.
#![recursion_limit = "256"]

pub mod calls;
pub mod chat;
pub mod cli;
pub mod experiment;
pub mod legacy;
pub mod live_fixtures;
mod media;
#[cfg(feature = "matrix-rust-webrtc")]
pub mod rust_webrtc;
pub mod session;
// The voice tests' participants film with it too.
#[cfg(any(test, feature = "matrix-libwebrtc"))]
#[cfg_attr(
    not(feature = "matrix-libwebrtc"),
    allow(dead_code, reason = "tests use only its camera")
)]
mod video;
pub mod voice;
pub mod voice_demo;

/// Check the linked native services and the SDK, without a session, network request or audio device.
pub fn check_build() {
    calls::check_native_build();
    let _ = matrix_sdk::Client::builder();
}

/// Cargo runs library tests from the crate directory; retain workspace-local fixtures.
#[cfg(test)]
fn test_data_directory() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(".local")
}

#[cfg(test)]
mod test_support;
