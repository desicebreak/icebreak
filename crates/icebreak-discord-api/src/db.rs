//! Embedded `fjall` key-value store for Discord caches, cookies, and the game
//! detection catalogue.
//!
//! All structured Discord state lives in one LSM-tree database under
//! `<data>/discord.db`, partitioned into keyspaces:
//!
//! - `meta`: singleton records (encrypted account snapshot, encrypted favourite
//!   GIFs, public GIF picker home, default sticker packs, build number, and
//!   persistent HTTP cookies).
//! - `messages`: message history, which isn't kept; unlinking clears what an
//!   earlier version saved there.
//! - `profiles`: encrypted user profiles per user / guild id.
//! - `lru`: 8-byte big-endian access timestamps (`p:<profile>`) so reads
//!   update recency without rewriting encrypted payloads.
//! - `games`: compacted game-detection index, executable rules, Steam SKUs,
//!   ETag, and last-validated timestamp.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use fjall::{Database, Keyspace, KeyspaceCreateOptions, PersistMode};

/// 4 MiB block cache: keeps desktop memory lean while absorbing hot reads.
const CACHE_BYTES: u64 = 4 * 1024 * 1024;
/// 64 MiB on-disk journal cap (minimum accepted by `fjall`).
const JOURNAL_BYTES: u64 = 64 * 1024 * 1024;
/// How much of what was written stays in memory. `fjall` keeps up to 64 MiB of
/// each keyspace, and reads as much back from the journal as it opens.
const WRITES_HELD: u64 = 2 * 1024 * 1024;

pub(crate) const META_ACCOUNT: &[u8] = b"account";
pub(crate) const META_NAMES: &[u8] = b"names";
pub(crate) const META_BUILD_NUMBER: &[u8] = b"build_number";
pub(crate) const META_COOKIES: &[u8] = b"cookies";
pub(crate) const META_FAVORITE_GIFS: &[u8] = b"favorite_gifs";
pub(crate) const META_GIF_HOME: &[u8] = b"gif_home";
pub(crate) const META_STICKER_PACKS: &[u8] = b"sticker_packs";

pub(crate) const LRU_PROFILE: u8 = b'p';

pub(crate) struct DiscordDb {
    db: Database,
    pub(crate) meta: Keyspace,
    pub(crate) messages: Keyspace,
    pub(crate) profiles: Keyspace,
    pub(crate) lru: Keyspace,
    pub(crate) games: Keyspace,
}

impl DiscordDb {
    /// Opens or creates the embedded `fjall` database at `dir`.
    pub(crate) fn open(dir: &Path) -> Result<Self> {
        create_private_dir(dir)?;
        let db = Database::builder(dir)
            .cache_size(CACHE_BYTES)
            .max_journaling_size(JOURNAL_BYTES)
            .worker_threads(1)
            .open()
            .with_context(|| format!("could not open Discord database at {}", dir.display()))?;
        let meta = db.keyspace("meta", KeyspaceCreateOptions::default)?;
        let messages = db.keyspace("messages", KeyspaceCreateOptions::default)?;
        let profiles = db.keyspace("profiles", KeyspaceCreateOptions::default)?;
        let lru = db.keyspace("lru", KeyspaceCreateOptions::default)?;
        let games = db.keyspace("games", KeyspaceCreateOptions::default)?;
        Ok(Self {
            db,
            meta,
            messages,
            profiles,
            lru,
            games,
        })
    }

    pub(crate) fn get(&self, ks: &Keyspace, key: impl AsRef<[u8]>) -> Option<Vec<u8>> {
        match ks.get(key) {
            Ok(Some(slice)) => Some(slice.to_vec()),
            Ok(None) => None,
            Err(error) => {
                tracing::warn!(%error, "could not read from Discord database");
                None
            }
        }
    }

    pub(crate) fn put(&self, ks: &Keyspace, key: impl AsRef<[u8]>, value: &[u8]) -> Result<()> {
        ks.insert(key.as_ref(), value)?;
        Ok(())
    }

    pub(crate) fn batch(&self) -> fjall::OwnedWriteBatch {
        self.db.batch()
    }

    pub(crate) fn persist(&self) {
        if let Err(error) = self.db.persist(PersistMode::SyncAll) {
            tracing::warn!(%error, "could not persist Discord database");
        }
    }

    /// Has the writes held in memory go to the tables on disk, on `fjall`'s own
    /// thread, once there are [`WRITES_HELD`] of them.
    pub(crate) fn settle(&self) {
        if self.db.write_buffer_size() < WRITES_HELD {
            return;
        }
        for keyspace in [
            &self.meta,
            &self.messages,
            &self.profiles,
            &self.lru,
            &self.games,
        ] {
            if let Err(error) = keyspace.rotate_memtable() {
                tracing::warn!(%error, "could not move Discord database writes to disk");
            }
        }
    }

    /// Records the current timestamp for `key` under `prefix`.
    pub(crate) fn touch_lru(&self, prefix: u8, key: &str) {
        let mut lru_key = Vec::with_capacity(key.len() + 2);
        lru_key.push(prefix);
        lru_key.push(b':');
        lru_key.extend_from_slice(key.as_bytes());
        let _ = self.lru.insert(lru_key, now_ms().to_be_bytes());
    }

    /// Records the current timestamp for `key` under `prefix` only when no
    /// timestamp is stored or the stored one is older than `window_ms`.
    pub(crate) fn touch_lru_if_stale(&self, prefix: u8, key: &str, window_ms: u64) {
        let mut lru_key = Vec::with_capacity(key.len() + 2);
        lru_key.push(prefix);
        lru_key.push(b':');
        lru_key.extend_from_slice(key.as_bytes());
        let now = now_ms();
        let fresh = self
            .lru
            .get(&lru_key)
            .ok()
            .flatten()
            .and_then(|bytes| <[u8; 8]>::try_from(&*bytes).ok())
            .map(u64::from_be_bytes)
            .is_some_and(|ts| now.saturating_sub(ts) < window_ms);
        if !fresh {
            let _ = self.lru.insert(lru_key, now.to_be_bytes());
        }
    }

    /// Removes the least-recently-used keys from `ks` and `lru` once their
    /// count exceeds `max_count`, trimming down to three quarters of the cap.
    pub(crate) fn prune_lru(&self, ks: &Keyspace, prefix: u8, max_count: usize) {
        let tag = [prefix, b':'];
        let mut entries: Vec<(u64, Vec<u8>)> = Vec::new();
        for guard in ks.iter() {
            let Ok(key) = guard.key() else { continue };
            let mut lru_key = Vec::with_capacity(key.len() + 2);
            lru_key.extend_from_slice(&tag);
            lru_key.extend_from_slice(&key);
            let ts = self
                .lru
                .get(&lru_key)
                .ok()
                .flatten()
                .and_then(|bytes| <[u8; 8]>::try_from(&*bytes).ok())
                .map_or(0, u64::from_be_bytes);
            entries.push((ts, key.to_vec()));
        }
        if entries.len() <= max_count {
            return;
        }
        entries.sort_unstable_by_key(|(ts, _)| *ts);
        let target = max_count.saturating_mul(3) / 4;
        let remove_count = entries.len().saturating_sub(target);
        let mut batch = self.db.batch();
        for (_, key) in entries.into_iter().take(remove_count) {
            let mut lru_key = Vec::with_capacity(key.len() + 2);
            lru_key.extend_from_slice(&tag);
            lru_key.extend_from_slice(&key);
            batch.remove(ks, key);
            batch.remove(&self.lru, lru_key);
        }
        if let Err(error) = batch.commit() {
            tracing::warn!(%error, "could not prune Discord database keyspace");
        }
    }

    /// Clears every account-scoped entry (account snapshot, learned names,
    /// favourite GIFs, GIF picker home, default sticker packs, messages,
    /// profiles, and LRU).
    pub(crate) fn clear_account_data(&self) {
        let mut batch = self.db.batch();
        for key in [
            META_ACCOUNT,
            META_NAMES,
            META_FAVORITE_GIFS,
            META_GIF_HOME,
            META_STICKER_PACKS,
        ] {
            batch.remove(&self.meta, key);
        }
        for ks in [&self.messages, &self.profiles, &self.lru] {
            for guard in ks.iter() {
                if let Ok(key) = guard.key() {
                    batch.remove(ks, key);
                }
            }
        }
        if let Err(error) = batch.commit() {
            tracing::warn!(%error, "could not clear Discord database entries");
        }
    }

    /// Updates the login header on every sealed entry after a token refresh.
    pub(crate) fn relabel_sealed(&self, earlier: &str, login: &str) {
        let mut batch = self.db.batch();
        for key in [META_ACCOUNT, META_NAMES, META_FAVORITE_GIFS] {
            if let Ok(Some(slice)) = self.meta.get(key) {
                let mut bytes = slice.to_vec();
                if crate::cache::sealed_relabel_bytes(&mut bytes, earlier, login) {
                    batch.insert(&self.meta, key, bytes);
                }
            }
        }
        for ks in [&self.profiles] {
            for guard in ks.iter() {
                let Ok((key, value)) = guard.into_inner() else {
                    continue;
                };
                let mut bytes = value.to_vec();
                if crate::cache::sealed_relabel_bytes(&mut bytes, earlier, login) {
                    batch.insert(ks, key, bytes);
                }
            }
        }
        if let Err(error) = batch.commit() {
            tracing::warn!(%error, "could not relabel Discord database entries");
        }
    }
}

pub(crate) fn open_standalone_games_db(dir: &Path) -> Result<(Database, Keyspace)> {
    create_private_dir(dir)?;
    let db = Database::builder(dir)
        .cache_size(2 * 1024 * 1024)
        .max_journaling_size(JOURNAL_BYTES)
        .worker_threads(1)
        .open()
        .with_context(|| {
            format!(
                "could not open game catalogue database at {}",
                dir.display()
            )
        })?;
    let games = db.keyspace("games", KeyspaceCreateOptions::default)?;
    Ok((db, games))
}

fn create_private_dir(dir: &Path) -> Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder
        .create(dir)
        .with_context(|| format!("could not create {}", dir.display()))
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| since.as_millis() as u64)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(db: &DiscordDb) -> u64 {
        // The flush is on another thread.
        for _ in 0..500 {
            if db.db.write_buffer_size() < WRITES_HELD {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        db.db.write_buffer_size()
    }

    #[test]
    fn large_writes_leave_memory_and_stay_readable() {
        let dir = tempfile::tempdir().unwrap();
        let value = |n: u8| vec![n; 3 * 1024 * 1024];
        {
            let db = DiscordDb::open(dir.path()).unwrap();
            db.put(&db.meta, META_BUILD_NUMBER, b"1").unwrap();
            db.settle();
            assert!(db.db.write_buffer_size() > 0, "a small write waits");
            db.put(&db.meta, META_ACCOUNT, &value(1)).unwrap();
            db.settle();
            assert!(held(&db) < WRITES_HELD);
            assert_eq!(db.get(&db.meta, META_ACCOUNT), Some(value(1)));
            db.put(&db.meta, META_ACCOUNT, &value(2)).unwrap();
        }
        // The journal gives back only what the tables don't have.
        let db = DiscordDb::open(dir.path()).unwrap();
        assert!(db.db.write_buffer_size() < 4 * 1024 * 1024);
        db.settle();
        assert!(held(&db) < WRITES_HELD);
        assert_eq!(db.get(&db.meta, META_ACCOUNT), Some(value(2)));
        assert_eq!(db.get(&db.meta, META_BUILD_NUMBER), Some(b"1".to_vec()));
    }
}
