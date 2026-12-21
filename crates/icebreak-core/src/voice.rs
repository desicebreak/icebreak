//! One persistent voice connection, owned by a native thread rather than the UI.
//! Matrix calls live in `icebreak-matrix` and Discord calls in
//! `icebreak-discord-voice`; `runner` runs whichever one is joined,
//! `icebreak-model` holds what a call is made of, and `icebreak-media` the
//! devices and the choices kept on disk, which every network's calls share.

mod runner;

pub(crate) use runner::Calls;
pub use runner::Controller;
