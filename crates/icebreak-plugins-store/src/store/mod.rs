//! The plugin directory Icebreak owns: what is installed, and what each plugin
//! keeps between runs.
//!
//! Everything lives under `<data>/plugins`:
//!
//! ```text
//! lock.toml            what is installed, and which plugins are on
//! grants.toml          what the person allowed; read by `permissions`
//! kv.db/               every plugin's key-value storage (fjall)
//! store/<sha256>/      manifest.toml and plugin.luau, content-addressed; the
//!                      current version and the one a roll back returns to
//! data/<id>/           a plugin's settings (`settings.toml`)
//! cache/               reserved for helper scratch; safe to delete
//! ```
//!
//! Nothing here runs a plugin. A module is hashed against the digest the lock
//! file records before its path is handed to anything, so a `store/` directory
//! that changed underneath Icebreak is refused with a sentence instead of
//! executed.
//!
//! Writes are the other half of what this file is for. A plugin's storage is
//! held in memory and written once the plugin has been quiet for a moment: a
//! plugin that saves on every message would otherwise flush on every message,
//! and the last write before a crash is worth less than the disk traffic of
//! all of them.

use std::collections::BTreeMap;

use std::fs;

use std::io::{Read, Write};

use std::path::{Path, PathBuf};

use std::sync::Arc;

use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context, Result};

use icebreak_plugin_api::{PluginId, PluginManifest};

use serde::{Deserialize, Serialize};

use serde_json::Value;

use sha2::{Digest, Sha256};

use crate::kv::PluginKv;

mod lock;
mod open;
mod stored;

pub use lock::*;
pub use stored::*;

/// The file naming what is installed.
const LOCK: &str = "lock.toml";

/// The manifest file inside each version directory of `store/`.
const MANIFEST_FILE: &str = "manifest.toml";

/// Where content-addressed plugin files sit, inside the plugin directory.
const STORE: &str = "store";

/// Where a module and an icon go when the manifest names neither.
const MODULE_FILE: &str = "plugin.luau";

const ICON_FILE: &str = "icon.png";

/// Where a version's assets go, one file per name the manifest gives.
const ASSETS: &str = "assets";

/// Where a plugin's settings sit, inside the plugin directory.
const DATA: &str = "data";

/// One plugin's settings, as the person set them.
const SETTINGS: &str = "settings.toml";

/// How long a plugin's storage waits after its last change before it is written.
const SAVE_DEBOUNCE: Duration = Duration::from_millis(500);

/// Bytes read from a module at a time while hashing it: enough to keep the hash
/// fast, small enough that an 8 MiB module is never in memory whole.
const HASH_CHUNK: usize = 64 << 10;

/// A plugin that has been fetched and checked, waiting to be written into the
/// store. Nothing here has run.
pub struct Package {
    pub id: PluginId,
    /// The repository it came from, as `fetch::Spec::source` names it.
    pub source: String,
    /// The folder in it, empty when the manifest is at the repository's root.
    pub path: String,
    /// The branch or tag it was fetched at; empty for the default branch.
    pub reference: String,
    /// The commit, which is the pin.
    pub rev: String,
    /// The manifest's text, written as `manifest.toml`.
    pub manifest: String,
    /// The module, written as `plugin.luau`.
    pub module: Vec<u8>,
    /// `icon.png`, when the manifest names one.
    pub icon: Option<Vec<u8>>,
    /// The pictures and sounds its manifest names, by their names there, each
    /// already checked with [`icebreak_plugin_api::assets::check`].
    pub assets: Vec<(String, Vec<u8>)>,
}

/// The plugin directory, and the storage it has read so far.
pub struct Store {
    root: PathBuf,
    /// Embedded `fjall` key-value store, opened lazily on first storage use.
    kv: Option<Arc<PluginKv>>,
    /// Storage loaded for plugins that have used it, with its byte count and
    /// whether it is waiting to be written.
    storage: BTreeMap<PluginId, Stored>,
    /// When the oldest unwritten change was made, for the debounce.
    dirty_since: Option<Instant>,
}

#[cfg(test)]
mod tests;
