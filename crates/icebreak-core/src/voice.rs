//! One persistent voice connection, owned by a native thread rather than the UI.
//! Each network's session offers its account's calls (`CallProvider`, in
//! `icebreak-protocol`); `runner` runs whichever one is joined,
//! `icebreak-model` holds what a call is made of, and `icebreak-media` the
//! devices and the choices kept on disk, which every network's calls share.

mod runner;

pub use runner::Controller;
