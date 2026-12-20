//! The last successful registry fetch, kept in an embedded `fjall` database
//! (`<data>/plugin-marketplace.db`) encoded with MessagePack so binary WebP
//! icons stay raw bytes without base64 expansion.

use std::{
    path::Path,
    sync::Mutex,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result};
use fjall::{Database, KeyspaceCreateOptions};
use serde::{Deserialize, Serialize};

use super::{Catalog, fetch};

/// Reopening never extends the window in which installs or updates may use a copy.
pub const FRESH_FOR: Duration = Duration::from_secs(60);
const MAX_BYTES: usize = 8 * 1024 * 1024;
const KEYSPACE: &str = "marketplace";
const SNAPSHOT_KEY: &[u8] = b"snapshot";
const CACHE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_JOURNAL_BYTES: u64 = 64 * 1024 * 1024;

// A page may close and reopen before the first read is done. Let that read
// publish first, so reopening doesn't clone the same repository again.
static READ: Mutex<()> = Mutex::new(());

#[derive(Deserialize, Serialize)]
pub(super) struct Snapshot {
    pub(super) source: String,
    pub(super) rev: String,
    pub(super) index: String,
    pub(super) entries: Vec<(String, String)>,
    pub(super) icons: Vec<(String, Vec<u8>)>,
}

impl Snapshot {
    pub(super) fn catalog(&self) -> Result<Catalog, String> {
        Catalog::read(
            &self.source,
            &self.rev,
            &self.index,
            &self.entries,
            &self.icons,
        )
        .map_err(|refusal| refusal.text())
    }
}

#[derive(Deserialize, Serialize)]
struct Cached {
    url: String,
    saved_at_ms: u64,
    snapshot: Snapshot,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn open_db(path: &Path) -> Result<Database> {
    std::fs::create_dir_all(path)
        .with_context(|| format!("could not create {}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700));
    }
    Database::builder(path)
        .cache_size(CACHE_BYTES)
        .max_journaling_size(MAX_JOURNAL_BYTES)
        .worker_threads(1)
        .open()
        .with_context(|| format!("could not open {}", path.display()))
}

/// Reads a recent copy, or fetches and saves a new one. Refreshes always go
/// to Git. A cache failure never prevents opening a valid upstream catalog.
pub fn load_cached(url: &str, path: &Path, refresh: bool) -> Result<Catalog, String> {
    let _read = READ
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if !refresh && let Some(catalog) = from_disk(url, path) {
        return Ok(catalog);
    }

    let snapshot = fetch(url)?;
    let result = snapshot.catalog()?;
    let cached = Cached {
        url: url.to_owned(),
        saved_at_ms: now_ms(),
        snapshot,
    };
    if let Err(error) = cached.save(path, MAX_BYTES) {
        tracing::debug!(%error, "could not save the marketplace snapshot");
        // A successful refresh supersedes the old snapshot even if the new
        // catalog is too large for the cache.
        clear_disk(path);
    }
    Ok(result)
}

fn clear_disk(path: &Path) {
    if !path.is_dir() {
        let _ = std::fs::remove_file(path);
        return;
    }
    if let Ok(db) = open_db(path)
        && let Ok(ks) = db.keyspace(KEYSPACE, KeyspaceCreateOptions::default)
    {
        let _ = ks.remove(SNAPSHOT_KEY);
    }
}

impl Cached {
    fn save(&self, path: &Path, limit: usize) -> Result<usize> {
        let bytes =
            rmp_serde::to_vec_named(self).context("could not encode marketplace snapshot")?;
        if bytes.len() > limit {
            anyhow::bail!("marketplace snapshot exceeds cache limit");
        }
        let db = open_db(path)?;
        let ks = db
            .keyspace(KEYSPACE, KeyspaceCreateOptions::default)
            .context("could not open marketplace keyspace")?;
        ks.insert(SNAPSHOT_KEY, bytes.as_slice())
            .context("could not write marketplace snapshot")?;
        Ok(bytes.len())
    }
}

fn from_disk(url: &str, path: &Path) -> Option<Catalog> {
    if !path.is_dir() {
        return None;
    }
    let db = open_db(path).ok()?;
    let ks = db.keyspace(KEYSPACE, KeyspaceCreateOptions::default).ok()?;
    let bytes = ks.get(SNAPSHOT_KEY).ok()??;
    if bytes.len() > MAX_BYTES {
        return None;
    }
    let cached: Cached = rmp_serde::from_slice(&bytes).ok()?;
    if cached.url != url {
        return None;
    }
    let elapsed_ms = now_ms().checked_sub(cached.saved_at_ms)?;
    let age = Duration::from_millis(elapsed_ms);
    if age >= FRESH_FOR {
        return None;
    }
    let mut catalog = cached.snapshot.catalog().ok()?;
    catalog.age = age;
    Some(catalog)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_limit_applies_to_the_complete_encoded_snapshot() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("plugin-marketplace.db");
        let cached = Cached {
            url: "registry".into(),
            saved_at_ms: now_ms(),
            snapshot: Snapshot {
                source: "source".into(),
                rev: "rev".into(),
                index: "api = 1\nplugins = []\n".into(),
                entries: vec![],
                icons: vec![("icon".into(), vec![123; 10_000])],
            },
        };
        let size = rmp_serde::to_vec_named(&cached).unwrap().len();
        assert!(cached.save(&path, size - 1).is_err());
        assert!(!path.exists());
        assert_eq!(cached.save(&path, size).unwrap(), size);
        assert!(from_disk("registry", &path).is_some());
        assert!(from_disk("another", &path).is_none());
    }
}
