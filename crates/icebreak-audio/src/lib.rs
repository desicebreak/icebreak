//! Icebreak's sound: the audio devices and what plays through them
//! (`audio_io`), the sounds and the soundboard, the microphone's processing
//! (noise suppression, levelling, echo and reverb) and the settings that
//! shape it. Everything with a thread of its own for audio is here, and
//! nothing that knows a network. `icebreak-core` re-exports every module at
//! its old path.

pub mod audio_io;
#[cfg(feature = "discord")]
pub mod declick;
#[cfg(feature = "discord")]
pub mod dereverb;
#[cfg(feature = "discord")]
pub mod hearing;
pub mod leveling;
pub mod meter;
pub mod noise;
pub mod push_to_talk;
#[cfg(feature = "discord")]
pub mod ring;
pub mod sounds;
#[cfg(feature = "discord")]
pub mod stream_audio;
pub mod voice_modules;
pub mod volume;
