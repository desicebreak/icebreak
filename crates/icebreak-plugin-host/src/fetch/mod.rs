//! `icebreak-plugins fetch`: what a plugin's repository holds, read once and
//! handed to the parent.
//!
//! It runs for seconds in a process of its own, so `gix` and its 18 MiB leave
//! with it. Nothing a fetched repository contains is executed: the manifest is
//! read as JSON, the module and the icon are read as bytes from git's objects,
//! and no file the repository names ever becomes a path this process opens for
//! writing outside a temporary directory of its own.
//!
//! ## How the two sides talk
//!
//! This is the whole protocol: **one JSON object on stdout**, tagged by `kind`.
//!
//! ```json
//! {"kind":"plugin","source":"…","path":"plugins/foo","reference":"main",
//!  "rev":"051b765b…","manifest":"{…}","entry":"/tmp/.icebreak-plugin-1-0/plugin.js",
//!  "icon":null}
//! {"kind":"index","source":"…","paths":["plugins/foo","plugins/quiet-hours"]}
//! {"kind":"error","error":"That repository has no icebreak-plugin.toml at its root."}
//! ```
//!
//! The module and the icon are written to a temporary directory under the
//! system temp directory, whose path the object carries; the parent copies them
//! into the store and deletes the directory. Nothing is copied into the store
//! from here, and a fetch that prints nothing successful leaves nothing behind.
//! The directory is left in place only after the object
//! naming it has been written, because a report that never reached the parent
//! would otherwise name files this process deleted.
//!
//! It is JSON and files rather than one self-contained object because a module
//! is up to 8 MiB and the parent wants to write it into the store once, not
//! carry it through a pipe; and it is a separate process at all because this
//! binary links the git machinery the app must never hold.

use std::io::Write;

use std::path::{Path, PathBuf};

use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Context, bail};

use icebreak_plugin_api::manifest::PluginManifest;

use icebreak_plugin_api::{API_VERSION, limits};

use serde::{Deserialize, Serialize};

#[cfg(target_os = "android")]
mod android;
mod git;

mod module;

mod registry;

mod url;

pub use registry::{run_catalog, run_verify};

use git::Cap;

use url::Source;

mod scratch;

use scratch::*;

/// The manifest a plugin's folder holds.
pub const MANIFEST_FILE: &str = "icebreak-plugin.toml";

/// The index a repository's root may hold, so a URL that names no folder can
/// still offer what the repository carries.
pub const INDEX_FILE: &str = "icebreak-plugins.toml";

/// The largest manifest read: a manifest is metadata, which runs to kilobytes.
const MANIFEST_CAP: Cap = Cap {
    bytes: 1 << 20,
    label: "a manifest is at most 1 MiB",
};

/// An index is a handful of folder names, and is bounded like a manifest.
const INDEX_CAP: Cap = Cap {
    bytes: 1 << 20,
    label: "an index is at most 1 MiB",
};

/// A module's cap, the same number the parent refuses one at.
const MODULE_CAP: Cap = Cap {
    bytes: limits::MAX_MODULE_BYTES,
    label: "a module is at most 8 MiB",
};

/// An icon's cap, the size a registry may hold one at: a picture the review
/// dialog draws at 64×64 to 256×256, and the marketplace at 128×128.
const ICON_CAP: Cap = Cap {
    bytes: limits::MAX_ICON_BYTES,
    label: "an icon is at most 64 KiB",
};

/// An asset's cap, the same number the parent refuses one at.
const ASSET_CAP: Cap = Cap {
    bytes: icebreak_plugin_api::assets::MAX_ASSET_BYTES,
    label: "an asset is at most 512 KiB",
};

/// What a fetch found, as the parent reads it.
///
/// The parent mirrors this shape in its own crate; the field names are the
/// protocol, so changing one changes both sides.
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Report {
    /// One plugin: its folder, its commit, and where its files were written.
    Plugin {
        /// The repository's address, as the lock file records it: no ref and no
        /// folder in it, since those are the two fields below.
        source: String,
        /// The folder inside the repository, empty when the plugin is at its
        /// root. It travels with the pin, so an update reads the same folder.
        path: String,
        /// The branch, tag or commit asked for, or `HEAD`.
        reference: String,
        /// The full id of the commit that was read.
        rev: String,
        /// `icebreak-plugin.toml`'s text, exactly as the repository holds it.
        manifest: String,
        /// The entry module, written under the temporary directory; `null`
        /// for a plugin that only sets tweaks, commands or settings.
        entry: Option<String>,
        /// The icon, when the manifest names one and it was read.
        icon: Option<String>,
        /// Each picture and sound the manifest names under `assets`, by name,
        /// and where it was written; left out when there are none.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        assets: Vec<AssetFile>,
    },
    /// A repository that holds several plugins and no manifest at its root: the
    /// folders its index lists, each reviewed and installed on its own.
    Index {
        /// The repository's address, as the lock file records it.
        source: String,
        /// The folders the index lists, each holding a `icebreak-plugin.toml`.
        paths: Vec<String>,
    },
    /// Why there is nothing to install, as one sentence a person reads.
    Error {
        /// The sentence itself.
        error: String,
    },
    /// A registry, read for the marketplace tab: its index, its entries, and
    /// where its icons were written.
    Catalog {
        /// The registry's address, as the page shows it.
        source: String,
        /// The commit it was read at.
        rev: String,
        /// `index.toml`'s text, which the app reads the ids and the delistings
        /// from.
        index: String,
        /// Each entry file, by its path in the registry.
        entries: Vec<EntryFile>,
        /// Each icon, by its path in the registry and where it was written.
        icons: Vec<IconFile>,
        /// The directory the icons were written to, which the parent deletes
        /// once it has read them; `null` when there are none.
        scratch: Option<String>,
    },
    /// One entry, checked against the plugin it pins. This is what a
    /// registry's CI prints for an entry it accepts.
    Verified {
        /// The plugin's id, as the entry declares it.
        id: String,
        /// The commit that was read, which is the entry's pin.
        rev: String,
        /// The SHA-256 of the module at that commit, which is the entry's.
        sha256: String,
    },
}

/// One entry file of a registry, as text.
#[derive(Debug, Serialize)]
pub struct EntryFile {
    /// Its path in the registry, as `plugins/<id>.json`.
    pub path: String,
    /// The file's text, exactly as the repository holds it.
    pub text: String,
}

/// One asset of a plugin, written where the parent copies it from.
#[derive(Debug, Serialize)]
pub struct AssetFile {
    /// Its name in the manifest's `assets`.
    pub name: String,
    /// Where it was written.
    pub path: String,
}

/// One icon of a registry, written where the parent copies it from.
#[derive(Debug, Serialize)]
pub struct IconFile {
    /// Its path in the registry, as `icons/<id>.webp`.
    pub path: String,
    /// The file it was written to.
    pub file: String,
    /// Its size in bytes, which the parent caps.
    pub bytes: u64,
}

/// What a fetch found, and the files it wrote, which go when this does.
#[derive(Debug)]
pub struct Fetched {
    /// What to print for the parent.
    pub report: Report,
    /// The directory the module and icon were written to, if any.
    handoff: Option<Scratch>,
}

impl Fetched {
    /// Leaves the written files in place, for the parent to copy and delete.
    pub fn keep(self) {
        if let Some(handoff) = self.handoff {
            handoff.keep();
        }
    }
}

/// Runs `fetch` with the arguments after the subcommand, and returns the exit
/// status: zero when a plugin or an index was printed, one when an error was.
pub fn run(arguments: Vec<String>) -> i32 {
    match url(arguments).and_then(|url| fetch(&url)) {
        Ok(fetched) => {
            // The files stay only now: a report that failed to print has told
            // the parent nothing, so nothing would come for them.
            if let Err(error) = print(&fetched.report) {
                eprintln!("icebreak-plugins: the report couldn't be written: {error}");
                return 1;
            }
            fetched.keep();
            0
        }
        Err(error) => {
            let report = Report::Error {
                error: error.to_string(),
            };
            if let Err(write) = print(&report) {
                eprintln!("icebreak-plugins: the error couldn't be written: {write}");
            }
            1
        }
    }
}

/// Fetches what `url` names, and writes the files it read to a directory of
/// their own.
///
/// On success the caller owns the files: they stay until the [`Fetched`] is
/// dropped, and [`Fetched::keep`] leaves them for the parent. On failure
/// everything this made is gone before the error returns.
pub fn fetch(url: &str) -> anyhow::Result<Fetched> {
    let source = Source::parse(url)?;
    // The scratch directory sits in the system temp directory, and holds the
    // bare repository alone; it is gone before this returns either way.
    let work = Scratch::new(".icebreak-fetch")?;
    let snapshot = git::Snapshot::open(&source, work.path())?;

    let Some(text) = snapshot.file(Path::new(MANIFEST_FILE), MANIFEST_CAP)? else {
        return index_or_nothing(&source, &snapshot);
    };
    let text = String::from_utf8(text)
        .map_err(|_| anyhow::anyhow!("`{MANIFEST_FILE}` isn't UTF-8 text"))?;
    let manifest = PluginManifest::parse(&text)
        .map_err(|error| anyhow::anyhow!("Its `{MANIFEST_FILE}` can't be used: {error}."))?;

    let handoff = Scratch::new(".icebreak-plugin")?;
    let entry = module(&snapshot, &manifest, handoff.path())?;
    let icon = icon(&snapshot, &manifest, handoff.path())?;
    let assets = assets(&snapshot, &manifest, handoff.path())?;
    Ok(Fetched {
        report: Report::Plugin {
            source: source.repo.clone(),
            path: source.path.clone().unwrap_or_default(),
            reference: source.reference_name().to_owned(),
            rev: snapshot.commit,
            manifest: text,
            entry,
            icon,
            assets,
        },
        handoff: Some(handoff),
    })
}

/// A repository's root index, or the sentence that says why there is neither a
/// plugin nor one.
fn index_or_nothing(source: &Source, snapshot: &git::Snapshot) -> anyhow::Result<Fetched> {
    if let Some(path) = &source.path {
        bail!(
            "`{path}` in `{}` has no `{MANIFEST_FILE}`; a plugin's folder holds one",
            source.repo
        );
    }
    let Some(text) = snapshot.file(Path::new(INDEX_FILE), INDEX_CAP)? else {
        bail!(
            "`{}` has no `{MANIFEST_FILE}` at its root and no `{INDEX_FILE}` either; name one of \
             its folders with `#path=plugins/<name>`",
            source.repo
        );
    };
    let text =
        String::from_utf8(text).map_err(|_| anyhow::anyhow!("`{INDEX_FILE}` isn't UTF-8 text"))?;
    Ok(Fetched {
        report: Report::Index {
            source: source.repo.clone(),
            paths: index_paths(snapshot, &text)?,
        },
        handoff: None,
    })
}

/// The index's folders, each checked to be a folder of this commit that holds a
/// plugin.
fn index_paths(snapshot: &git::Snapshot, text: &str) -> anyhow::Result<Vec<String>> {
    let index: IndexText = toml::from_str(text).map_err(|error| {
        anyhow::anyhow!("`{INDEX_FILE}` isn't an index Icebreak reads: {error}")
    })?;
    if index.api != API_VERSION {
        bail!(
            "`{INDEX_FILE}` is for plugin API {}, and this Icebreak speaks {API_VERSION}",
            index.api
        );
    }
    let mut paths = Vec::with_capacity(index.plugins.len());
    for listed in index.plugins {
        // A folder that climbs out of the repository is refused before it is
        // looked for, and the index says what the repository holds, so a folder
        // it names that holds nothing is the repository's own bug: said once,
        // here, instead of at every install. The tree is already fetched, so
        // checking costs no second clone.
        let path = url::clean_path(&listed)?;
        // One folder listed twice is one plugin offered twice; an index holds
        // tens of folders, so a scan costs less than a set.
        if paths.contains(&path) {
            bail!("`{INDEX_FILE}` lists `{path}` twice");
        }
        if snapshot
            .file(&Path::new(&path).join(MANIFEST_FILE), MANIFEST_CAP)?
            .is_none()
        {
            bail!("`{INDEX_FILE}` lists `{listed}`, which holds no `{MANIFEST_FILE}`");
        }
        paths.push(path);
    }
    Ok(paths)
}

/// A repository's index, as `{ "api": 1, "plugins": ["plugins/foo"] }`.
#[derive(Deserialize)]
struct IndexText {
    api: u32,
    plugins: Vec<String>,
}

/// Writes the module the manifest names under `out`, and returns its path.
fn module(
    snapshot: &git::Snapshot,
    manifest: &PluginManifest,
    out: &Path,
) -> anyhow::Result<Option<String>> {
    let Some(named) = &manifest.entry else {
        // A plugin that only sets named points or changes the interface has no
        // module; there is nothing to write and nothing to load.
        return Ok(None);
    };
    let shown = named.display().to_string();
    let relative = manifest.resolve(named).with_context(|| {
        format!("`{MANIFEST_FILE}` names `{shown}`, which isn't a path inside the plugin's folder")
    })?;
    let bytes = snapshot
        .file(&relative, MODULE_CAP)?
        .with_context(|| format!("`{MANIFEST_FILE}` names `{shown}`, which isn't in the plugin"))?;
    // Syntax and UTF-8 validity are checked before the parent ever hears of it.
    module::check(&bytes, &shown)?;
    write(out, &relative, &bytes).map(Some)
}

/// Writes the icon the manifest names under `out`, and returns its path.
fn icon(
    snapshot: &git::Snapshot,
    manifest: &PluginManifest,
    out: &Path,
) -> anyhow::Result<Option<String>> {
    let Some(named) = &manifest.icon else {
        return Ok(None);
    };
    let shown = named.display().to_string();
    let relative = manifest.resolve(named).with_context(|| {
        format!("`{MANIFEST_FILE}` names `{shown}`, which isn't a path inside the plugin's folder")
    })?;
    let bytes = snapshot
        .file(&relative, ICON_CAP)?
        .with_context(|| format!("`{MANIFEST_FILE}` names `{shown}`, which isn't in the plugin"))?;
    write(out, &relative, &bytes).map(Some)
}

#[cfg(test)]
mod tests;
