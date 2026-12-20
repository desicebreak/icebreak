//! The desktop owns presentation; this task owns the networks and voice.
//! Matrix and Discord are Cargo features, so a build carries either or both.
//! Each network runs in its own module beside this one: `matrix_chat` and
//! `discord_text`. This module routes the UI's commands to them.
//!
//! - `icebreak-model`: rooms, servers, members, messages, pictures.
//! - `protocol`: `Command`, `Event` and their payloads.
//! - `icebreak-media`: the picture decoders.
//! - `runner`: the actor that starts the networks and voice.
//!
//! Every name is re-exported here, so `chat::X` paths hold.

mod runner;
#[cfg(test)]
mod tests;

pub use icebreak_media::decoders::*;
pub use icebreak_model::chat::*;
pub use icebreak_protocol::chat::*;
pub use runner::*;
