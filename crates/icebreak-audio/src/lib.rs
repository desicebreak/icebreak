//! Icebreak's sound: the audio devices and what plays through them
//! (`audio_io`), the sounds, the microphone's processing
//! (noise suppression, levelling, echo and gain (`apm`), and reverb) and the settings that
//! shape it. Everything with a thread of its own for audio is here, and
//! nothing that knows a network. `icebreak-core` re-exports every module at
//! its old path.

#[cfg(feature = "apm")]
pub mod apm;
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
