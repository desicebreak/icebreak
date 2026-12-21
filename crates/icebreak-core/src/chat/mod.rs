//! The desktop owns presentation; this task owns the networks and voice.
//! Matrix and Discord are Cargo features, so a build carries either or both.
//! Each network runs on its own: Matrix in `icebreak-matrix`, Discord in
//! `icebreak-discord-text`. This module routes the UI's commands to them.
//!
//! - `icebreak-model`: rooms, servers, members, messages, pictures.
//! - `icebreak-protocol`: `Command`, `Event` and their payloads.
//! - `icebreak-media`: the picture decoders.
//! - `runner`: the actor that starts the networks and voice.

#[cfg(all(test, feature = "matrix", feature = "discord"))]
mod live_tests;
mod runner;
#[cfg(test)]
mod tests;

pub use runner::*;
