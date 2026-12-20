//! The application's state: `Application`, `AppState`, the actions and effects, the state
//! of every area and what reads it, and the hook tables the assembler fills. The behaviour
//! of the areas is above it (`icebreak-app-conversation` and the crates beside it), and
//! `dispatch` and `apply` in `icebreak-core`. See `docs/architecture.md`.
//!
//! The layers below it keep the paths the application's code names them by (`chat`,
//! `voice`, `clock`, …), so the area crates import them from here.

pub mod action;
pub mod discord;
#[cfg(feature = "plugins")]
pub mod plugins;
pub mod startup;
pub mod state;
pub use state::*;

pub use icebreak_audio::{audio_io, noise, sounds, volume};
#[cfg(feature = "discord")]
pub use icebreak_discord_voice::soundboard;
pub use icebreak_model::{emoji, frames, ids, network, picture};
pub use icebreak_protocol::runtime;
pub use icebreak_text::{clock, i18n, links, mention};

/// The chat model and the protocol: what `icebreak-core::chat` re-exports of both.
pub mod chat {
    pub use icebreak_media::decoders::*;
    pub use icebreak_model::chat::*;
    pub use icebreak_protocol::chat::*;
}

/// The voice types and the devices a call remembers: what `icebreak-core::voice` re-exports,
/// less its runner.
pub mod voice {
    pub use icebreak_media::voice_devices::{
        Chosen, DEVICES, ShareAudio, devices, list_devices, trim_after_call,
    };
    pub use icebreak_model::voice::*;
}

/// Everything an area's behaviour names: the state, the action and effect types and the
/// common imports.
pub mod prelude {
    pub use crate::state::prelude::*;
}
