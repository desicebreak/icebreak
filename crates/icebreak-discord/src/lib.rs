//! Icebreak's Discord connection: account login, the gateway, messages and voice.
//! See docs/discord/README.md.
//!
//! A facade over the crates the connection is split into, so each module
//! keeps its path here: [`icebreak_discord_proto`] (Discord's payloads and
//! the account's snapshot), [`icebreak_discord_voice_net`] (voice's
//! transport) and [`icebreak_discord_api`] (the session: login, gateway,
//! REST, cache and the service).

pub use icebreak_discord_api::*;
pub use icebreak_discord_proto::*;
pub use icebreak_discord_voice_net::*;
