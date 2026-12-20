//! One persistent voice connection, owned by a native thread rather than the UI.
//! Matrix calls live in `icebreak-matrix` and Discord calls in `discord_voice`;
//! `runner` runs whichever one is joined, `icebreak-model` holds what a call
//! is made of, which the audio, camera and stream modules share, and
//! `icebreak-media`'s `voice_choice` what every call remembers of this machine.

mod runner;

#[allow(
    unused_imports,
    reason = "a build with neither network doesn't call them"
)]
pub(crate) use icebreak_media::voice_choice::{Chosen, devices, trim_after_call};
pub use icebreak_media::voice_choice::{DEVICES, ShareAudio, list_devices};
pub use icebreak_model::voice::*;
pub(crate) use runner::Calls;
pub use runner::Controller;
