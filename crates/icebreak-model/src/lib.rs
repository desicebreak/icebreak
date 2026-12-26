//! What the window shows and the networks fill in: rooms, servers, members,
//! messages, pictures, and who is in a call. The commands and events that
//! carry them are `icebreak-protocol`'s. `icebreak-core` re-exports every
//! module at its old path.
//!
//! With `discord`, the data types Discord's payloads become are here too:
//! activities, the activity feed's entries, apps' commands, permission bits
//! and the pictures its cache keeps. Reading them from Discord's JSON is
//! `icebreak-discord-proto`'s; this crate depends on no Discord crate.

pub mod activity;
pub mod activity_feed;
pub mod call_details;
pub mod capability;
pub mod chat;
pub mod commands;
pub mod density;
pub mod directory;
pub mod emoji;
pub mod frames;
pub mod ids;
pub mod kept;
pub mod link;
pub mod network;
pub mod picture;
pub mod report;
pub mod retry;
pub mod search;
pub mod secrets;
pub mod sign_in;
pub mod voice;
pub mod voice_roster;

// libwebrtc's archive, where libyuv is, for the tests of the converter.
#[cfg(all(test, not(target_os = "linux")))]
use webrtc_sys as _;
