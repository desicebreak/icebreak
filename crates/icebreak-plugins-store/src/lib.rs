//! The plugin system's lower half: what is installed ([`store`], [`registry`],
//! [`installing`]), what a plugin may do and reach ([`permissions`], [`grants`],
//! [`scopes`], [`powerful`], [`network`], [`socket`], [`transport`]), and what
//! its calls may cost ([`rates`], [`usage`], budget).
//!
//! It knows nothing of what the interface draws: the manifest's `ui` section,
//! the slots, the Plugins page and the settings form are in
//! `icebreak-plugins-ui`, which builds on this crate. `icebreak-plugins` keeps
//! the old paths, so callers name `icebreak_plugins::store` and the rest as
//! before. See `docs/plugins/`.

pub mod budget;
pub mod code_block;
pub mod devtools;
pub mod fetch;
pub mod files;
pub mod grants;
pub mod installing;
mod kv;
pub mod listen;
pub mod media;
pub mod network;
pub mod oauth;
pub mod pending;
pub mod permissions;
pub mod powerful;
pub mod rates;
pub mod registry;
pub mod review;
pub mod safe_mode;
pub mod scopes;
pub mod socket;
pub mod store;
mod toml_file;
pub mod transport;
pub mod uploads;
pub mod usage;

/// The plugin API version this Icebreak speaks; a manifest names it as `api`.
pub const API: u32 = 1;

/// What a plugin's folder names its manifest.
pub const MANIFEST: &str = "icebreak-plugin.toml";

/// The variable naming a folder of plugins to load as they are, one
/// subfolder each, for writing and trying a plugin.
pub const FOLDER_VARIABLE: &str = "ICEBREAK_PLUGINS_DIR";

/// The helper's process and sandbox, under the name this crate's modules know
/// it by.
pub use icebreak_plugins_spawn as spawn;
