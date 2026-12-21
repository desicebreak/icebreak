//! The desktop owns presentation; this task owns the networks and voice.
//! A program registers the networks it carries (`icebreak_protocol::backend::Network`);
//! each runs as a session of its own, Matrix in `icebreak-matrix` and
//! Discord in `icebreak-discord-text`, and `runner` routes the UI's
//! commands to them.
//!
//! - `icebreak-model`: rooms, servers, members, messages, pictures.
//! - `icebreak-protocol`: `Command`, `Event` and their payloads, and the
//!   `Network` a session runs for.
//! - `icebreak-media`: the picture decoders.
//! - `runner`: the router that starts the sessions and voice.

mod runner;
#[cfg(test)]
mod tests;

pub use runner::*;
