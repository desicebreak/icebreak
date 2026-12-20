//! The part of the plugin system that talks to the helper process ([`bridge`]),
//! and the one view of its state the interface reads ([`view`]).
//!
//! This crate knows about plugins and nothing about Icebreak. It never names
//! the application's state, a message, a window or a Discord route: the
//! application hands it values and takes back decisions, and the tap points —
//! the send path, the event path and the menus — live in `icebreak-app-state`,
//! in `plugins`. Keeping that line is what makes this crate readable on its
//! own, so a type from the application appearing here is the mistake to look
//! for.
//!
//! [`bridge`] is the one part that talks to the helper process: it is here
//! because what crosses the pipe is a plugin's business, and it asks the
//! application for the two things it can't give itself — the threads its work
//! runs on ([`bridge::tasks::Spawn`]) and the application's state as the wire
//! carries it ([`bridge::world::World`]). See `docs/plugins/`.
//!
//! What a manifest says, what is installed and what the helper's process and
//! sandbox are live in `icebreak-plugins-ui`, `icebreak-plugins-store` and
//! `icebreak-plugins-spawn`; use those crates directly.

pub mod bridge;
pub mod view;
