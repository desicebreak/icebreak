//! The games Discord detects, from its `/games/detectable`, kept on disk in
//! `fjall` as a compact index of this platform's executables and Steam IDs.
//! Memory holds only sorted hashes of known executable file names; when a
//! scan encounters a matching process, its rules are point-read from `fjall`.

#[cfg(test)]
mod tests;

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet, hash_map::DefaultHasher},
    fs::File,
    hash::{Hash, Hasher},
    io::{BufReader, Read},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, Weak},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, ensure};

use fjall::{Database, Keyspace, PersistMode};

use serde::{Deserialize, Serialize};

use crate::{
    api::{Api, GameList},
    db::{DiscordDb, open_standalone_games_db},
};

mod find;
mod inspect_cache;

pub(super) use find::find;
pub use inspect_cache::*;

const MAX_FILE: u64 = 32 * 1024 * 1024;

/// How often the list is asked for again. An unchanged list costs only an
/// answer that it's the same.
pub(super) const MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);

/// The most file names whose rules are kept in memory.
const KEPT_NAMES: usize = 256;

const KEY_META: &[u8] = b"meta";

const PREFIX_RULE: &[u8] = b"r:";

const PREFIX_STEAM: &[u8] = b"s:";

static STANDALONE_STORES: Mutex<Option<HashMap<PathBuf, Weak<GameStore>>>> = Mutex::new(None);

#[derive(Debug, Deserialize)]
struct Game {
    #[serde(default)]
    id: Option<String>,
    name: Box<str>,
    #[serde(default)]
    executables: Vec<Executable>,
    #[serde(default)]
    third_party_skus: Vec<Sku>,
}

#[derive(Debug, Deserialize)]
struct Executable {
    name: String,
    os: String,
    #[serde(default)]
    is_launcher: bool,
    #[serde(default)]
    arguments: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Sku {
    distributor: String,
    id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TomlCatalog {
    games: Vec<Game>,
}

#[derive(Debug, Serialize, Deserialize)]
struct CatalogMeta {
    names: Vec<u64>,
    with_arguments: Vec<u64>,
    rules: usize,
    updated_secs: u64,
    #[serde(default)]
    etag: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct StoredRule {
    suffix: String,
    windows: bool,
    #[serde(default)]
    arguments: Option<String>,
    #[serde(default)]
    game_id: Option<u64>,
    game_name: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct StoredGame {
    #[serde(default)]
    id: Option<u64>,
    name: String,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct GameInfo {
    pub(super) id: Option<u64>,
    pub(super) name: Box<str>,
}

impl GameInfo {
    fn of(game: &Game) -> Arc<Self> {
        Arc::new(Self {
            id: game.id.as_deref().and_then(|id| id.parse().ok()),
            name: game.name.clone(),
        })
    }

    fn from_stored(stored: StoredGame) -> Arc<Self> {
        Arc::new(Self {
            id: stored.id,
            name: stored.name.into_boxed_str(),
        })
    }
}

struct Rule {
    suffix: Box<str>,
    windows: bool,
    arguments: Option<Box<str>>,
    game: Arc<GameInfo>,
}

impl Rule {
    fn from_stored(stored: StoredRule) -> Self {
        Self {
            suffix: stored.suffix.into_boxed_str(),
            windows: stored.windows,
            arguments: stored.arguments.map(String::into_boxed_str),
            game: Arc::new(GameInfo {
                id: stored.game_id,
                name: stored.game_name.into_boxed_str(),
            }),
        }
    }
}

impl Executable {
    /// The path the rule matches the end of, and its lowercase file name.
    fn rule(&self) -> Option<(String, String)> {
        let windows = self.os == "win32";
        let suffix = normalize(
            self.name.trim_start_matches('>'),
            windows || self.os == "darwin",
        );
        let file = suffix.rsplit('/').next().filter(|s| !s.is_empty())?;
        let file = file.to_lowercase();
        Some((suffix, file))
    }
}

#[derive(Clone)]
pub(super) enum StoreTarget {
    Shared,
    Standalone(PathBuf),
}

pub(super) enum GameStore {
    Shared(Arc<DiscordDb>),
    Standalone { db: Database, games: Keyspace },
}

impl GameStore {
    fn open(target: &StoreTarget) -> Result<Option<Arc<Self>>> {
        match target {
            StoreTarget::Shared => Ok(crate::cache::db().map(|db| Arc::new(Self::Shared(db)))),
            StoreTarget::Standalone(path) => Ok(Some(Self::open_standalone(path)?)),
        }
    }

    pub(super) fn open_standalone(path: &Path) -> Result<Arc<Self>> {
        let mut guard = STANDALONE_STORES
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let map = guard.get_or_insert_with(HashMap::new);
        if let Some(existing) = map.get(path).and_then(Weak::upgrade) {
            return Ok(existing);
        }
        let (db, games) = open_standalone_games_db(path)?;
        let store = Arc::new(Self::Standalone { db, games });
        map.retain(|_, weak| weak.strong_count() > 0);
        map.insert(path.to_path_buf(), Arc::downgrade(&store));
        Ok(store)
    }

    fn keyspace(&self) -> &Keyspace {
        match self {
            Self::Shared(db) => &db.games,
            Self::Standalone { games, .. } => games,
        }
    }

    fn batch(&self) -> fjall::OwnedWriteBatch {
        match self {
            Self::Shared(db) => db.batch(),
            Self::Standalone { db, .. } => db.batch(),
        }
    }

    fn persist(&self) {
        match self {
            Self::Shared(db) => db.persist(),
            Self::Standalone { db, .. } => {
                if let Err(error) = db.persist(PersistMode::SyncAll) {
                    tracing::warn!(%error, "could not persist game catalogue database");
                }
            }
        }
    }

    fn read_meta(&self) -> Option<CatalogMeta> {
        let slice = self.keyspace().get(KEY_META).ok()??;
        rmp_serde::from_slice(&slice).ok()
    }

    fn write_meta(&self, meta: &CatalogMeta) -> Result<()> {
        let encoded = rmp_serde::to_vec_named(meta)?;
        self.keyspace().insert(KEY_META, encoded)?;
        self.persist();
        Ok(())
    }

    fn read_rules(&self, hash: u64) -> Option<Vec<Rule>> {
        let slice = self.keyspace().get(rule_key(hash)).ok()??;
        let stored: Vec<StoredRule> = rmp_serde::from_slice(&slice).ok()?;
        Some(stored.into_iter().map(Rule::from_stored).collect())
    }

    fn read_steam(&self, id: u64) -> Option<Arc<GameInfo>> {
        let slice = self.keyspace().get(steam_key(id)).ok()??;
        let stored: StoredGame = rmp_serde::from_slice(&slice).ok()?;
        Some(GameInfo::from_stored(stored))
    }

    fn replace_all(
        &self,
        meta: &CatalogMeta,
        rules: &HashMap<u64, Vec<StoredRule>>,
        steam: &HashMap<u64, StoredGame>,
    ) -> Result<()> {
        let ks = self.keyspace();
        let mut batch = self.batch();
        for guard in ks.prefix(PREFIX_RULE) {
            if let Ok(key) = guard.key()
                && key
                    .get(PREFIX_RULE.len()..)
                    .and_then(|bytes| <[u8; 8]>::try_from(bytes).ok())
                    .map(u64::from_be_bytes)
                    .is_none_or(|hash| !rules.contains_key(&hash))
            {
                batch.remove(ks, key);
            }
        }
        for guard in ks.prefix(PREFIX_STEAM) {
            if let Ok(key) = guard.key()
                && key
                    .get(PREFIX_STEAM.len()..)
                    .and_then(|bytes| <[u8; 8]>::try_from(bytes).ok())
                    .map(u64::from_be_bytes)
                    .is_none_or(|id| !steam.contains_key(&id))
            {
                batch.remove(ks, key);
            }
        }
        for (&hash, entries) in rules {
            batch.insert(ks, rule_key(hash), rmp_serde::to_vec_named(entries)?);
        }
        for (&id, game) in steam {
            batch.insert(ks, steam_key(id), rmp_serde::to_vec_named(game)?);
        }
        batch.insert(ks, KEY_META, rmp_serde::to_vec_named(meta)?);
        batch.commit()?;
        self.persist();
        Ok(())
    }
}

#[derive(Default)]
struct MemoryIndex {
    rules: HashMap<u64, Vec<Rule>>,
    steam: HashMap<u64, Arc<GameInfo>>,
}

#[derive(Default)]
enum Backing {
    #[default]
    None,
    Db(Arc<GameStore>),
    Memory(Arc<MemoryIndex>),
}

#[derive(Default)]
pub(super) struct Catalog {
    backing: Backing,
    /// Hashes of lowercase executable file names known to the catalogue, and
    /// of those whose rules need command-line arguments; both sorted.
    names: Vec<u64>,
    with_arguments: Vec<u64>,
    rules: usize,
    /// Rules cached in memory per file-name hash.
    kept: RefCell<HashMap<u64, Box<[Rule]>>>,
}

pub(super) fn host_os() -> &'static str {
    if cfg!(target_os = "windows") {
        "win32"
    } else if cfg!(target_os = "macos") {
        "darwin"
    } else {
        "linux"
    }
}

fn name_hash(file: &str) -> u64 {
    let mut hash = DefaultHasher::new();
    file.hash(&mut hash);
    hash.finish()
}

fn rule_key(hash: u64) -> [u8; 10] {
    let mut key = [0_u8; 10];
    key[..2].copy_from_slice(PREFIX_RULE);
    key[2..].copy_from_slice(&hash.to_be_bytes());
    key
}

fn steam_key(id: u64) -> [u8; 10] {
    let mut key = [0_u8; 10];
    key[..2].copy_from_slice(PREFIX_STEAM);
    key[2..].copy_from_slice(&id.to_be_bytes());
    key
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| since.as_secs())
        .unwrap_or_default()
}

fn filter_game(mut game: Game) -> Option<Game> {
    game.executables.retain(|exe| {
        !exe.is_launcher
            && !exe.name.is_empty()
            && (exe.os == host_os() || (cfg!(target_os = "linux") && exe.os == "win32"))
    });
    game.third_party_skus
        .retain(|sku| sku.distributor == "steam" && sku.id.is_some());
    let valid = !game.name.trim().is_empty()
        && game.name.chars().count() <= 128
        && game
            .id
            .as_deref()
            .is_none_or(|id| id.parse::<u64>().is_ok_and(|n| n > 0))
        && (!game.executables.is_empty() || !game.third_party_skus.is_empty());
    valid.then_some(game)
}

fn read_json_games(reader: impl Read, visit: impl FnMut(Game) -> Result<()>) -> Result<usize> {
    // Filter each entry as it is read. Keeping all platforms/SKUs until the
    // complete 13+ MiB response is parsed needlessly doubles peak allocations.
    struct Games<F>(F);
    impl<'de, F: FnMut(Game) -> Result<()>> serde::de::Visitor<'de> for Games<F> {
        type Value = usize;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a game catalogue array")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            mut self,
            mut seq: A,
        ) -> std::result::Result<Self::Value, A::Error> {
            let mut count = 0;
            while let Some(game) = seq.next_element::<Game>()? {
                if let Some(game) = filter_game(game) {
                    (self.0)(game).map_err(serde::de::Error::custom)?;
                    count += 1;
                }
            }
            Ok(count)
        }
    }
    use serde::Deserializer;
    let mut decoder = serde_json::Deserializer::from_reader(BufReader::new(reader));
    let count = (&mut decoder).deserialize_seq(Games(visit))?;
    decoder.end()?;
    Ok(count)
}

fn read_toml_games(text: &str, mut visit: impl FnMut(Game) -> Result<()>) -> Result<usize> {
    let parsed: TomlCatalog = toml::from_str(text)?;
    let mut count = 0;
    for game in parsed.games {
        if let Some(game) = filter_game(game) {
            visit(game)?;
            count += 1;
        }
    }
    Ok(count)
}

/// Opens a list file, refusing one too big to be Discord's.
fn open_file(path: &Path) -> Result<File> {
    let file = File::open(path)?;
    ensure!(
        file.metadata()?.len() <= MAX_FILE,
        "game catalogue exceeds 32 MiB"
    );
    Ok(file)
}
