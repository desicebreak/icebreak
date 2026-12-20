//! Installed themes are checked and pinned in a content-addressed store
//! under `<data>/themes`: `store/<sha256>/` holds each version's files and
//! `lock.json` names the version each theme is at, where it came from and
//! the one before, to roll back to. A theme comes from a local folder or, by
//! way of [`super::remote`], from a commit of a GitHub repository.

use std::collections::BTreeMap;

use std::fmt::Write as _;

use std::fs;

use std::io::Write as _;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use serde::Deserialize;

use serde_json::Value;

use sha2::{Digest, Sha256};

use super::check::{self, Files, Report, Strictness};

use super::{MANIFEST, Package, theme_path};

mod themes_2;

pub use themes_2::*;

const LOCK: &str = "lock.toml";

const STORE: &str = "store";

/// The lock file version this reads and writes.
const LOCK_VERSION: u64 = 1;

/// A theme fetched from its repository and checked, waiting for the person to
/// install it. Nothing in it runs.
#[derive(Clone, Debug)]
pub struct Fetched {
    pub source: String,
    /// The folder in the repository, empty when `theme.toml` is at its root.
    pub path: String,
    pub reference: String,
    /// The commit read, which is the pin.
    pub rev: String,
    pub files: Files,
    pub report: Report,
    /// It came from the marketplace's catalog, at the commit and digest it
    /// lists, rather than from an address the person gave.
    pub listed: bool,
}

impl Fetched {
    /// Checks what the helper read, refusing a source that isn't a public
    /// GitHub repository.
    pub fn new(
        source: String,
        path: String,
        reference: String,
        rev: String,
        files: Files,
    ) -> Result<Self, String> {
        if !check::github(&source) {
            return Err(
                "Themes come from public GitHub repositories for now; that address isn't one"
                    .into(),
            );
        }
        let report = check::check(&files, Strictness::Install);
        if let Some(reason) = report.reason() {
            return Err(format!("This theme can't be installed: {reason}"));
        }
        Ok(Fetched {
            source,
            path,
            reference,
            rev,
            files,
            report,
            listed: false,
        })
    }

    /// Reads and validates a local folder for installation.
    pub fn local(folder: &Path) -> Result<Self, String> {
        let folder = fs::canonicalize(folder).map_err(|error| error.to_string())?;
        let files = Files::read(&folder)?;
        let report = check::check(&files, Strictness::Install);
        if let Some(reason) = report.reason() {
            return Err(format!("This theme can't be installed: {reason}"));
        }
        Ok(Self {
            source: folder.to_string_lossy().into_owned(),
            path: String::new(),
            reference: String::new(),
            rev: String::new(),
            files,
            report,
            listed: false,
        })
    }

    pub fn package(&self) -> &Package {
        self.report
            .package
            .as_ref()
            .expect("a passed check has its package")
    }
}

/// One installed theme, as the lock file names it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
pub struct Entry {
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub path: String,
    #[serde(default, rename = "ref")]
    pub reference: String,
    #[serde(default)]
    pub rev: String,
    #[serde(default)]
    pub store: String,
    #[serde(default)]
    pub manifest_sha256: String,
    #[serde(default)]
    pub origin: String,
    /// What it costs to run, as its check said at install: the gallery's
    /// line, which a version's files can't change.
    #[serde(default)]
    pub cost: String,
    #[serde(default)]
    pub previous: Option<Box<Entry>>,
}

/// An installed theme, read back from the store and checked again.
#[derive(Clone, Debug)]
pub struct Installed {
    pub id: String,
    pub entry: Entry,
    pub folder: PathBuf,
    pub package: Package,
}

/// The installed theme store.
pub struct Themes {
    root: PathBuf,
}

#[cfg(test)]
mod tests;
