//! The plugin system's knowledge: what a manifest may say ([`ui`]), its own
//! settings ([`settings`]), the points it switches in Icebreak's behaviour
//! ([`tweaks`]), the marketplace and the store that hold what is installed
//! ([`marketplace`], [`store`], [`registry`]), what a plugin may do and reach
//! ([`permissions`], [`grants`], [`network`]), and what the Plugins page in
//! settings shows ([`page`]).
//!
//! This crate is the half of the plugin system that knows about plugins and
//! nothing about Icebreak. It never names the application's state, a message, a
//! window or a Discord route: the application hands it values and takes back
//! decisions, and the tap points — the send path, the event path and the menus
//! — live in `icebreak-core`, in `plugins`. Keeping that line is what makes this
//! crate readable on its own, so a type from the application appearing here is
//! the mistake to look for.
//!
//! [`bridge`] is the one part that talks to the helper process: it is here
//! because what crosses the pipe is a plugin's business, and it asks the
//! application for the two things it can't give itself — the threads its work
//! runs on ([`bridge::tasks::Spawn`]) and the application's state as the wire
//! carries it ([`bridge::world::World`]). See `docs/plugins/`.
//!
//! Most of the modules live in three crates, which this one re-exports under
//! their old paths: `icebreak-plugins-store` (what is installed, what a plugin
//! may reach), `icebreak-plugins-spawn` (the helper's process and sandbox) and
//! `icebreak-plugins-ui` (what the interface draws from a manifest).

pub mod bridge;
pub mod view;

pub use icebreak_plugins_spawn as spawn;
pub use icebreak_plugins_store::{
    API, FOLDER_VARIABLE, MANIFEST, budget, code_block, devtools, fetch, files, grants, installing,
    listen, media, network, oauth, permissions, powerful, rates, registry, safe_mode, scopes,
    socket, store, transport, uploads, usage,
};
pub use icebreak_plugins_ui::*;
