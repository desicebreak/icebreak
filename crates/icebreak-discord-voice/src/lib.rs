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
