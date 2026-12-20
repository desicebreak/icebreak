//! Discord's voice: a call's session and what it hears and says
//! (`discord_voice`, `discord_audio`, `discord_video`), the soundboard, voice
//! messages and their recorder. The transport is `icebreak-discord-voice-net`,
//! the session `icebreak-discord-api`, and the sound and video the call plays
//! and sends `icebreak-audio` and `icebreak-media`. `icebreak-core` runs it from
//! its voice runner and keeps the module paths it had.

pub mod discord_audio;
pub mod discord_video;
pub mod discord_voice;
pub mod soundboard;
pub mod voice_message;
pub mod voice_recorder;

// What these modules name by the paths they had in `icebreak-core`.
pub(crate) use icebreak_audio::{audio_io, hearing, noise, ring, voice_modules, volume};
#[cfg(test)]
pub(crate) use icebreak_audio::{leveling, push_to_talk};
pub(crate) use icebreak_media::{camera, decode, encode, stream_worker, video, video_player};
#[cfg(test)]
pub(crate) use icebreak_model::frames;
pub(crate) use icebreak_model::picture;

pub(crate) mod chat {
    pub use icebreak_model::chat::*;
    pub use icebreak_protocol::chat::*;
}

pub(crate) mod voice {
    pub use icebreak_media::voice_devices::{Chosen, ShareAudio, devices, trim_after_call};
    pub use icebreak_model::voice::*;
}
