//! The marketplace's registry, as a repository's CI and the helper read it.
//!
//! `docs/plugins/marketplace.md`: a registry is a git repository holding one entry file per
//! plugin, its icons, and an index built by CI. Nothing about it is served:
//! browsing fetches the repository and reads files.
//!
//! ```text
//! icebreak-plugins/
//!   plugins/com.example.word-filter.json   kind, repo, path, rev, sha256, category, tags
//!   icons/com.example.word-filter.webp     128×128, ≤ 24 KiB
//!   index.json                             built by CI
//! ```
//!
//! Two subcommands use this module:
//!
//! * `catalog <URL>` reads a registry for the app to browse: the index, every
//!   entry it lists, and every icon, which it writes to a temporary directory
//!   for the parent to copy and delete. It checks nothing beyond what it must
//!   to know which files to read, because the app refuses a broken entry on
//!   its own and the rest of the catalog still lists.
//! * `verify-entry <FILE>` is what a registry's CI runs on a pull request, and
//!   what a maintainer runs before reading the source: it checks the entry's
//!   schema, its license and source link, fetches the commit it pins, hashes
//!   the module and compares, validates the manifest, refuses a bare `*` host,
//!   and measures the icon. Without it, *Reviewed* would mean nothing.
//!
//! Shared file and license rules live in `icebreak_plugin_api::marketplace`.
//! The verifier also checks the fetched repository against the listing.

use std::path::{Path, PathBuf};

use anyhow::{Context, bail};

use icebreak_plugin_api::capability::HostPattern;

use icebreak_plugin_api::manifest::PluginManifest;

use icebreak_plugin_api::{API_VERSION, PluginId};

use serde::Deserialize;

use serde_json::json;

use sha2::{Digest, Sha256};

use super::git::{Cap, Snapshot};

use super::{Fetched, MANIFEST_CAP, MANIFEST_FILE, Report, Scratch};

use icebreak_plugin_api::marketplace::{
    ENTRIES as ENTRY_DIR, ICON_BYTES, ICON_SIDE, ICONS as ICON_DIR, INDEX as INDEX_FILE, id_of,
    inside, is_hex, osi_approved, webp_size,
};

mod verify_theme;

pub use verify_theme::*;

/// What a theme is: this one file and what it names. A theme's entry pins its
/// hash where a plugin's pins its module's.
pub const THEME_FILE: &str = "theme.toml";

/// An index and an entry are metadata: kilobytes, like a manifest.
const INDEX_CAP: Cap = Cap {
    bytes: 1 << 20,
    label: "a registry index is at most 1 MiB",
};

const ENTRY_CAP: Cap = Cap {
    bytes: 1 << 20,
    label: "a registry entry is at most 1 MiB",
};

/// An icon is measured at the size the app draws it, and no larger.
const ICON_CAP: Cap = Cap {
    bytes: ICON_BYTES as u64,
    label: "a registry icon is at most 24 KiB",
};

/// What `index.json` holds.
#[derive(Debug, Deserialize)]
pub struct Index {
    pub api: u32,
    /// The plugin ids this registry lists, in the order the tab shows them.
    pub plugins: Vec<String>,
    /// What it took down, and whether running it is what it was taken down
    /// for.
    #[serde(default)]
    pub delisted: Vec<Delisted>,
}

#[derive(Debug, Deserialize)]
pub struct Delisted {
    pub id: String,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub security: bool,
}

/// What an entry lists. No `kind` is a plugin: registries listed nothing else
/// before themes, and their entries still read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Plugin,
    /// A `theme.json` package: no module, and so no permissions.
    Theme,
}

/// One entry, as `plugins/<id>.json` writes it.
#[derive(Debug, Deserialize)]
pub struct Entry {
    #[serde(default)]
    pub kind: Kind,
    #[serde(default)]
    pub api: Option<u64>,
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub authors: Vec<String>,
    pub repo: String,
    #[serde(default)]
    pub path: String,
    pub rev: String,
    pub sha256: String,
    /// What the row is filed under and searched by. The checker has no rule
    /// about either: a listing may be filed under a new category.
    #[serde(default)]
    #[allow(dead_code, reason = "part of the listing checked by the client")]
    pub category: String,
    #[serde(default)]
    #[allow(dead_code, reason = "part of the listing checked by the client")]
    pub tags: Vec<String>,
    pub source: String,
    pub license: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub permissions: Permissions,
}

#[derive(Debug, Default, Deserialize)]
pub struct Permissions {
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub network: Vec<String>,
}

impl Entry {
    /// Reads one entry file and checks everything CI can check without
    /// fetching the plugin: its schema, its pin, its license, the source link
    /// a maintainer reads, the hosts it may reach, and which icon file is
    /// its own.
    /// Reads an entry strictly: an https:// repository and nothing else.
    ///
    /// The application's install check reads entries with its own type; this
    /// one is what the registry's own tests hold the rule to, and what
    /// [`Entry::parse_verifying`] relaxes for the one local case.
    #[cfg(test)]
    pub fn parse(text: &str, file: &str) -> anyhow::Result<Entry> {
        Self::read(text, file, false)
    }

    /// Reads an entry that is being verified on this machine, where the
    /// repository it pins may be one that isn't fetched yet.
    ///
    /// The difference is `file://`, and only that: `verify-entry` runs on a
    /// checkout — a registry's CI, or a person reviewing a pull request — and
    /// there the entry has to be checked against the repository beside it. A
    /// registry the application installs from never gets this, so a published
    /// entry still cannot name a path on someone's disk.
    pub fn parse_verifying(text: &str, file: &str) -> anyhow::Result<Entry> {
        Self::read(text, file, true)
    }

    fn read(text: &str, file: &str, local_ok: bool) -> anyhow::Result<Entry> {
        let entry: Entry = toml::from_str(text)
            .with_context(|| format!("`{file}` isn't an entry Icebreak reads"))?;
        entry.check(file, local_ok)?;
        Ok(entry)
    }

    fn check(&self, file: &str, local_ok: bool) -> anyhow::Result<()> {
        match self.api {
            Some(api) if api == u64::from(API_VERSION) => {}
            Some(api) => {
                bail!(
                    "`{file}` is for plugin API {api}, and this Icebreak speaks API {API_VERSION}"
                )
            }
            None => bail!("`{file}` doesn't name its plugin API"),
        }
        if PluginId::parse(&self.id).is_err() {
            bail!("`{}` isn't a plugin id", self.id);
        }
        if id_of(file) != Some(self.id.as_str()) {
            bail!(
                "`{file}` holds the entry for `{}`, and its file name says another plugin",
                self.id
            );
        }
        if self.name.trim().is_empty() || self.version.trim().is_empty() {
            bail!("`{file}` has no name or no version");
        }
        let local =
            local_ok && self.repo.starts_with("file://") && self.repo.len() > "file://".len();
        if !fetchable(&self.repo) && !local {
            bail!(
                "`{}` isn't a repository Icebreak may fetch; use the https:// address",
                self.repo
            );
        }
        if !self.path.is_empty() && !inside(&self.path) {
            bail!(
                "`{}` isn't a folder inside the repository; it can't be absolute or climb out",
                self.path
            );
        }
        if !is_hex(&self.rev, 40) {
            bail!(
                "`{}` isn't a commit: an entry pins the full 40-character commit, not a branch",
                self.rev
            );
        }
        if !is_hex(&self.sha256, 64) {
            bail!(
                "`{}` isn't the SHA-256 of the {} the entry pins",
                self.sha256,
                match self.kind {
                    Kind::Plugin => "module",
                    Kind::Theme => THEME_FILE,
                }
            );
        }
        if !osi_approved(&self.license) {
            bail!(
                "`{}` isn't an OSI-approved license, and a listed plugin needs one",
                self.license
            );
        }
        // Review read the code at `source`: if it isn't the repository the
        // plugin installs from, review read something else.
        if !names(&self.source, &self.repo) {
            bail!(
                "its `source` is `{}`, and `repo` is `{}`: a listed plugin's source is the code \
                 review read, so it is that repository",
                self.source,
                self.repo
            );
        }
        for host in &self.permissions.network {
            if HostPattern::parse(host).is_err() {
                bail!(
                    "`{host}` isn't a host a plugin may reach; a bare `*` is refused, and a \
                     wildcard is written `*.example.com`"
                );
            }
        }
        if self.kind == Kind::Theme
            && !(self.permissions.capabilities.is_empty() && self.permissions.network.is_empty())
        {
            bail!(
                "`{file}` is a theme and asks for permissions, and a theme has no code to use them"
            );
        }
        if let Some(icon) = &self.icon
            && icon != &format!("{ICON_DIR}/{}.webp", self.id)
        {
            bail!(
                "its icon is `{icon}`, and the registry holds its own: `{ICON_DIR}/{}.webp`",
                self.id
            );
        }
        Ok(())
    }
}

/// A registry, read for browsing.
pub struct Catalog {
    pub index: String,
    /// Each entry file, by its path in the registry, as text.
    pub entries: Vec<(String, String)>,
    /// Each icon, by its path in the registry, and where it was written for
    /// the parent to copy.
    pub icons: Vec<(String, String, u64)>,
}

/// Reads a registry's index, its entries, and its icons.
pub fn catalog(snapshot: &Snapshot, out: &Scratch) -> anyhow::Result<Catalog> {
    let index = snapshot
        .file(Path::new(INDEX_FILE), INDEX_CAP)?
        .with_context(|| format!("this repository has no `{INDEX_FILE}` at its root"))?;
    let index =
        String::from_utf8(index).map_err(|_| anyhow::anyhow!("`{INDEX_FILE}` isn't UTF-8 text"))?;
    let listed: Index = toml::from_str(&index)
        .with_context(|| format!("`{INDEX_FILE}` isn't an index Icebreak reads"))?;
    if listed.api != API_VERSION {
        bail!(
            "`{INDEX_FILE}` is for plugin API {}, and this Icebreak speaks {API_VERSION}",
            listed.api
        );
    }
    // What was taken down is checked here too: a person who has one of these
    // is told why, so an id that isn't one, or a security delisting with no
    // reason, is a registry bug found before anyone is told.
    for entry in &listed.delisted {
        if PluginId::parse(&entry.id).is_err() {
            bail!(
                "`{INDEX_FILE}` delists `{}`, which isn't a plugin id",
                entry.id
            );
        }
        if listed.plugins.contains(&entry.id) {
            bail!("`{INDEX_FILE}` both lists and delists `{}`", entry.id);
        }
        if entry.security && entry.reason.trim().is_empty() {
            bail!(
                "`{INDEX_FILE}` delists `{}` for a security reason and doesn't say which",
                entry.id
            );
        }
    }
    let mut entries: Vec<(String, String)> = Vec::with_capacity(listed.plugins.len());
    let mut icons: Vec<(String, String, u64)> = Vec::with_capacity(listed.plugins.len());
    for id in &listed.plugins {
        // The app checks each entry; here the file only has to be read, so a
        // broken entry is one row the app refuses rather than a catalog that
        // doesn't load.
        let path = format!("{ENTRY_DIR}/{id}.toml");
        let Some(text) = snapshot.file(Path::new(&path), ENTRY_CAP).ok().flatten() else {
            continue;
        };
        let text = match String::from_utf8(text) {
            Ok(text) => text,
            Err(_) => continue,
        };
        let icon = toml::from_str::<Entry>(&text)
            .ok()
            .and_then(|entry| entry.icon);
        entries.push((path, text));
        if let Some(named) = icon {
            // A file the cap refuses, or one that isn't there, leaves this
            // entry without its picture; the app refuses the row on its own.
            let Some(bytes) = snapshot.file(Path::new(&named), ICON_CAP).ok().flatten() else {
                continue;
            };
            let size = bytes.len() as u64;
            let target = out.path().join(&named);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&target, &bytes)?;
            let file = target
                .to_str()
                .with_context(|| {
                    format!("`{}` isn't a path the parent can read", target.display())
                })?
                .to_owned();
            icons.push((named, file, size));
        }
    }
    Ok(Catalog {
        index,
        entries,
        icons,
    })
}

/// What a maintainer's CI gets from checking one entry.
pub struct Verified {
    pub id: String,
    pub rev: String,
    pub sha256: String,
}

/// Checks one entry file, and the plugin or theme it pins.
///
/// This is the review's half that a machine can do: the schema, the license
/// and source link a listing promises, the commit the entry pins, the hash of
/// the module at that commit, the manifest's own validity and hosts, and the
/// icon's size. A theme has no module and no manifest: its entry pins the hash
/// of its `theme.json`, which has to declare the entry's id. What is left for
/// the person merging the pull request is reading the source, which is what
/// *Reviewed* then means.
pub fn verify_entry(file: &Path) -> anyhow::Result<Verified> {
    let text = std::fs::read_to_string(file)
        .with_context(|| format!("could not read {}", file.display()))?;
    let shown = file
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| file.display().to_string());
    let entry = Entry::parse_verifying(&text, &shown)?;

    // The commit the entry pins, in the folder it names: the same fetch an
    // install does, so what CI checks is what a person gets.
    let work = Scratch::new(".icebreak-verify")?;
    let mut source = super::url::Source::parse(&entry.repo)?;
    source.reference = Some(entry.rev.clone());
    source.path = (!entry.path.is_empty()).then(|| entry.path.clone());
    let snapshot = Snapshot::open(&source, work.path())?;
    if !snapshot.commit.eq_ignore_ascii_case(&entry.rev) {
        bail!(
            "the entry pins `{}`, and its repository gave `{}`",
            entry.rev,
            snapshot.commit
        );
    }
    let sha256 = match entry.kind {
        Kind::Plugin => verify_plugin(&entry, &snapshot)?,
        Kind::Theme => verify_theme(&entry, &snapshot)?,
    };
    verify_icon(&entry, file)?;
    Ok(Verified {
        id: entry.id,
        rev: snapshot.commit,
        sha256,
    })
}

#[cfg(test)]
mod tests;
