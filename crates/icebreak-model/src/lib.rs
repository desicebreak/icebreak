//! What the window shows and the networks fill in: rooms, servers, members,
//! messages, pictures, and who is in a call. The commands and events that
//! carry them are `icebreak-protocol`'s. `icebreak-core` re-exports every
//! module at its old path.

pub mod call_details;
pub mod chat;
#[cfg(feature = "discord")]
mod conversions;
pub mod emoji;
pub mod frames;
pub mod ids;
pub mod network;
pub mod picture;
pub mod voice;
pub mod voice_roster;

// libwebrtc's archive, where libyuv is, for the tests of the converter.
#[cfg(test)]
use webrtc_sys as _;
