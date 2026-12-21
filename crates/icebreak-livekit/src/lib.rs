//! LiveKit's client side on a pure-Rust WebRTC stack.
//!
//! [`Room::connect`] joins a LiveKit room with LiveKit's own Rust signal
//! client (`livekit-api`) and two [str0m](https://github.com/algesten/str0m)
//! peer connections: the subscriber, which the server offers, and the
//! publisher, which this side offers once something is published. str0m does
//! ICE, DTLS-SRTP, RTP/RTCP and SCTP data channels with RustCrypto; nothing in
//! this crate compiles C or C++.
//!
//! Media crosses the crate's boundary as encoded frames or PCM: audio is
//! encoded through the [`AudioCodecs`] seam (pure-Rust Opus by default) and
//! played out through Icebreak's jitter buffer, and the transport never
//! touches pixels, so a hardware encoder's
//! bitstream can go straight to str0m's packetizer.
//!
//! The design, and what is still missing, is in `docs/matrix/rust-webrtc.md`.

mod audio;
mod e2ee;
mod engine;
mod error;
mod local_video;
mod net;
mod peer;
mod resume;
mod room;
mod sdp;
mod session;
mod signal;
mod track;
mod turn;
mod turn_link;
mod video;

pub use audio::{AudioCodecs, AudioEncoder, Ropus};
pub use e2ee::{EncryptionState, KeyRing};
pub use error::Error;
pub use local_video::{
    LocalVideoTrack, VideoLayer, VideoPublishOptions, VideoRequest, VideoRequests,
};
pub use net::{Connectivity, IceServer};
pub use room::{ConnectOptions, Room, RoomEvent, RoomEvents, Speaker};
pub use session::TokenSource;
pub use track::{LocalAudioTrack, PcmFrame, RemoteAudioTrack, TrackSource};
pub use video::{EncodedFrame, RemoteVideoTrack, VideoCodec};
