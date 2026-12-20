//! One persistent voice connection, owned by a native thread rather than the UI.
//! Matrix calls live in `matrix_voice` and Discord calls in `discord_voice`;
//! `runner` runs whichever one is joined, and `types` holds what a call is
//! made of, which the audio, camera and stream modules share.

mod runner;
mod types;

pub(crate) use runner::{Calls, Chosen, devices, trim_after_call};
pub use runner::{Controller, DEVICES, list_devices};
pub use types::*;
