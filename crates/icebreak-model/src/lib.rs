//! What the window shows and the networks fill in: rooms, servers, members,
//! messages, pictures, and who is in a call. The commands and events that
//! carry them are `icebreak-protocol`'s. `icebreak-core` re-exports every
//! module at its old path.
//!
//! With `discord`, the data types Discord's payloads become are here too:
//! activities, the activity feed's entries, apps' commands, permission bits
//! and the pictures its cache keeps. Reading them from Discord's JSON is
//! `icebreak-discord-proto`'s; this crate depends on no Discord crate.

#[cfg(feature = "discord")]
pub mod activity;
#[cfg(feature = "discord")]
pub mod activity_feed;
pub mod call_details;
pub mod capability;
pub mod chat;
#[cfg(feature = "discord")]
pub mod commands;
pub mod directory;
pub mod emoji;
pub mod frames;
pub mod ids;
#[cfg(feature = "discord")]
pub mod kept;
pub mod network;
#[cfg(feature = "discord")]
pub mod permission;
pub mod picture;
pub mod voice;
pub mod voice_roster;

// libwebrtc's archive, where libyuv is, for the tests of the converter.
#[cfg(test)]
use webrtc_sys as _;
