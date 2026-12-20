//! Discord's text chat: the rooms and servers its account shows (`discord`),
//! the service that answers the window's commands (`discord_text`), linking
//! the account (`discord_link`) and the network settings (`discord_network`).
//! The session is `icebreak-discord-api`, the payloads `icebreak-discord-proto`,
//! and the calls and voice messages `icebreak-discord-voice`. `icebreak-core`
//! runs it from its backend runner and keeps the module paths it had.

pub mod discord;
pub mod discord_link;
pub mod discord_network;
pub mod discord_text;

// What these modules name by the paths they had in `icebreak-core`.
pub(crate) use icebreak_discord_voice::{soundboard, voice_message, voice_recorder};
pub(crate) use icebreak_media::{clip, playback, video};
pub(crate) use icebreak_model::{ids, network};
pub(crate) use icebreak_protocol::runtime;
pub(crate) use icebreak_text::{clock, discord_markdown, i18n, mention, rich, spoiler};

pub(crate) mod chat {
    pub use icebreak_media::decoders::*;
    pub use icebreak_model::chat::*;
    pub use icebreak_protocol::chat::*;
}
