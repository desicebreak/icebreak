//! Discord's text chat: the rooms and servers its account shows (`discord`),
//! the service that answers the window's commands (`discord_text`), the
//! network's session, which links accounts too (`network`),
//! and how its connections are made (`discord_network`).
//! The session is `icebreak-discord-api`, the payloads `icebreak-discord-proto`,
//! and the calls and voice messages `icebreak-discord-voice`. `icebreak-core`
//! runs it from its backend runner and keeps the module paths it had.

pub mod discord;
mod discord_network;
pub mod discord_text;
pub mod network;
