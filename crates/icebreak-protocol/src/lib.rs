//! What the window and the networks say to each other: [`chat::Command`] and
//! [`chat::Event`] with their payloads, what the desktop gives the window
//! ([`desktop::Desktop`]), and the keybinds the two share. The things they
//! carry are `icebreak-model`'s. `icebreak-core` re-exports every module at
//! its old path.

pub mod backend;
pub mod chat;
pub mod desktop;
pub mod keybinds;
pub mod runtime;
pub mod share;
