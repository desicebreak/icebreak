//! Embedded `fjall` key-value store for plugin storage (`<data>/plugins/kv.db`).
//!
//! Each plugin's keys are namespaced as `<plugin_id>\0<key>` inside a single
//! `"storage"` keyspace, with JSON values encoded as MessagePack via
//! `rmp_serde`. The database directory is created lazily on the first write so a
//! Icebreak with no plugins leaves nothing behind on disk, and multiple `Store`
//! handles pointing at the same plugin directory share one open `fjall` handle
//! inside the process so directory locks never collide.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError, Weak};

use anyhow::{Context, Result};
use fjall::{Database, Keyspace, KeyspaceCreateOptions};
use icebreak_plugin_api::PluginId;
use serde_json::Value;

/// Directory name under `<data>/plugins/` holding the embedded KV store.
pub(crate) const DB_DIR: &str = "kv.db";
const KEYSPACE: &str = "storage";
const CACHE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_JOURNAL_BYTES: u64 = 64 * 1024 * 1024;

pub(crate) struct PluginKv {
    db: Database,
    storage: Keyspace,
}

static OPEN: LazyLock<Mutex<HashMap<PathBuf, Weak<PluginKv>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Opens (or reuses) `<plugins>/kv.db`. When `create` is false and the
/// directory does not exist yet, returns `Ok(None)` without creating anything.
pub(crate) fn open(plugins_root: &Path, create: bool) -> Result<Option<Arc<PluginKv>>> {
    let dir = plugins_root.join(DB_DIR);
    let mut map = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    map.retain(|_, weak| weak.strong_count() > 0);
    let canonical_key = std::fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
    if let Some(existing) = map
        .get(&canonical_key)
        .or_else(|| map.get(&dir))
        .and_then(Weak::upgrade)
    {
        return Ok(Some(existing));
    }
    if !create && !dir.is_dir() {
        return Ok(None);
    }
    std::fs::create_dir_all(&dir).with_context(|| format!("could not create {}", dir.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
    }
    let db = Database::builder(&dir)
        .cache_size(CACHE_BYTES)
        .max_journaling_size(MAX_JOURNAL_BYTES)
        .worker_threads(1)
        .open()
        .with_context(|| format!("could not open {}", dir.display()))?;
    let storage = db
        .keyspace(KEYSPACE, KeyspaceCreateOptions::default)
        .with_context(|| format!("could not open `{KEYSPACE}` in {}", dir.display()))?;
    let handle = Arc::new(PluginKv { db, storage });
    let key = std::fs::canonicalize(&dir).unwrap_or(dir);
    map.insert(key, Arc::downgrade(&handle));
    Ok(Some(handle))
}

fn prefix_for(plugin: &PluginId) -> Vec<u8> {
    let mut prefix = Vec::with_capacity(plugin.as_str().len() + 1);
    prefix.extend_from_slice(plugin.as_str().as_bytes());
    prefix.push(0);
    prefix
}

fn full_key(prefix: &[u8], key: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(prefix.len() + key.len());
    out.extend_from_slice(prefix);
    out.extend_from_slice(key.as_bytes());
    out
}

impl PluginKv {
    /// Reads every stored key for `plugin`.
    pub(crate) fn load_plugin(&self, plugin: &PluginId) -> Result<BTreeMap<String, Value>> {
        let prefix = prefix_for(plugin);
        let mut values = BTreeMap::new();
        for guard in self.storage.prefix(prefix.as_slice()) {
            let (raw_key, raw_val) = guard.into_inner()?;
            let Some(tail) = raw_key.strip_prefix(prefix.as_slice()) else {
                continue;
            };
            let Ok(key) = std::str::from_utf8(tail) else {
                continue;
            };
            match rmp_serde::from_slice::<Value>(&raw_val) {
                Ok(value) => {
                    values.insert(key.to_owned(), value);
                }
                Err(error) => {
                    tracing::warn!(%plugin, key, %error, "skipped an unreadable plugin storage entry");
                }
            }
        }
        Ok(values)
    }

    /// Replaces `plugin`'s stored keys with `values` in one atomic batch.
    pub(crate) fn save_plugin(
        &self,
        plugin: &PluginId,
        values: &BTreeMap<String, Value>,
    ) -> Result<()> {
        let prefix = prefix_for(plugin);
        let mut stale: Vec<Vec<u8>> = Vec::new();
        for guard in self.storage.prefix(prefix.as_slice()) {
            let raw_key = guard.key()?;
            let keep = raw_key
                .strip_prefix(prefix.as_slice())
                .and_then(|tail| std::str::from_utf8(tail).ok())
                .is_some_and(|key| values.contains_key(key));
            if !keep {
                stale.push(raw_key.to_vec());
            }
        }

        let mut batch = self.db.batch();
        for key in stale {
            batch.remove(&self.storage, key);
        }
        for (key, value) in values {
            let encoded = rmp_serde::to_vec_named(value)
                .with_context(|| format!("could not encode storage key `{key}` for {plugin}"))?;
            batch.insert(&self.storage, full_key(&prefix, key), encoded);
        }
        batch
            .commit()
            .with_context(|| format!("could not commit storage for {plugin}"))?;
        Ok(())
    }

    /// Deletes every key stored for `plugin`.
    pub(crate) fn delete_plugin(&self, plugin: &PluginId) -> Result<()> {
        let prefix = prefix_for(plugin);
        let mut keys: Vec<Vec<u8>> = Vec::new();
        for guard in self.storage.prefix(prefix.as_slice()) {
            keys.push(guard.key()?.to_vec());
        }
        if keys.is_empty() {
            return Ok(());
        }
        let mut batch = self.db.batch();
        for key in keys {
            batch.remove(&self.storage, key);
        }
        batch
            .commit()
            .with_context(|| format!("could not delete storage for {plugin}"))?;
        Ok(())
    }

    /// Whether `plugin` currently has any persisted keys.
    #[cfg(test)]
    pub(crate) fn has_plugin(&self, plugin: &PluginId) -> bool {
        let prefix = prefix_for(plugin);
        self.storage.prefix(prefix.as_slice()).next().is_some()
    }
}
