//! The desktop owns presentation; this task owns the networks and voice.
//! Matrix and Discord are Cargo features, so a build carries either or both.
//! Each network runs in its own module beside this one: `matrix_chat` and
//! `discord_text`. This module routes the UI's commands to them.
//!
//! - `model`: rooms, servers, members, messages, pictures.
//! - `protocol`: `Command`, `Event` and their payloads.
//! - `decode`: the picture decoders.
//! - `runner`: the actor that starts the networks and voice.
//!
//! Every name is re-exported here, so `chat::X` paths hold.

mod decode;
mod model;
mod protocol;
mod runner;
#[cfg(test)]
mod tests;

pub use decode::*;
pub use model::*;
pub use protocol::*;
pub use runner::*;
