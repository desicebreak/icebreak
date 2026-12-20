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

/// Inspects a standalone `fjall` game cache directory (used by integration tests).
pub fn inspect_cache(path: &Path) -> Option<(usize, Option<String>)> {
    let store = GameStore::open_standalone(path).ok()?;
    let meta = store.read_meta()?;
    Some((meta.rules, meta.etag))
}

impl Catalog {
    /// Opens an existing `fjall`-backed catalogue and returns its age.
    pub(super) fn load_store(target: &StoreTarget) -> Option<(Self, Option<Duration>)> {
        let store = GameStore::open(target).ok()??;
        let meta = store.read_meta()?;
        let age = SystemTime::now()
            .duration_since(UNIX_EPOCH + Duration::from_secs(meta.updated_secs))
            .ok();
        let catalog = Self {
            backing: Backing::Db(store),
            names: meta.names,
            with_arguments: meta.with_arguments,
            rules: meta.rules,
            kept: RefCell::new(HashMap::new()),
        };
        Some((catalog, age))
    }

    /// Reads a catalogue from a `fjall` directory, a TOML file (`[[games]]`),
    /// or a Discord JSON catalogue file.
    pub(super) fn read(path: &Path) -> Result<Self> {
        if path.is_dir() {
            let store = GameStore::open_standalone(path)?;
            let meta = store
                .read_meta()
                .context("game catalogue database has no metadata")?;
            return Ok(Self {
                backing: Backing::Db(store),
                names: meta.names,
                with_arguments: meta.with_arguments,
                rules: meta.rules,
                kept: RefCell::new(HashMap::new()),
            });
        }
        let file = open_file(path)?;
        let mut names = Vec::new();
        let mut with_arguments = Vec::new();
        let mut rule_count = 0;
        let mut index = MemoryIndex::default();
        let collect = |game: Game| -> Result<()> {
            let mut info = None;
            for sku in &game.third_party_skus {
                if let Some(id) = sku.id.as_deref().and_then(|id| id.parse().ok()) {
                    let info = info.get_or_insert_with(|| GameInfo::of(&game));
                    index.steam.entry(id).or_insert_with(|| info.clone());
                }
            }
            for exe in &game.executables {
                let Some((suffix, file)) = exe.rule() else {
                    continue;
                };
                let hash = name_hash(&file);
                names.push(hash);
                if exe.arguments.is_some() {
                    with_arguments.push(hash);
                }
                rule_count += 1;
                index.rules.entry(hash).or_default().push(Rule {
                    suffix: suffix.into_boxed_str(),
                    windows: exe.os == "win32",
                    arguments: exe.arguments.as_deref().map(Into::into),
                    game: info.get_or_insert_with(|| GameInfo::of(&game)).clone(),
                });
            }
            Ok(())
        };
        if path.extension().and_then(|e| e.to_str()) == Some("toml") {
            let text = std::fs::read_to_string(path)?;
            read_toml_games(&text, collect)?;
        } else {
            read_json_games(file, collect)?;
        }
        dedup_sorted(&mut names);
        dedup_sorted(&mut with_arguments);
        Ok(Self {
            backing: Backing::Memory(Arc::new(index)),
            names,
            with_arguments,
            rules: rule_count,
            kept: RefCell::new(HashMap::new()),
        })
    }

    pub(super) fn prepare<'a>(&self, paths: impl IntoIterator<Item = (&'a str, bool)>) {
        let kept = self.kept.borrow();
        let wanted: HashSet<u64> = paths
            .into_iter()
            .flat_map(|(path, windows)| file_names(path, windows))
            .map(|file| name_hash(&file))
            .filter(|hash| self.names.binary_search(hash).is_ok() && !kept.contains_key(hash))
            .collect();
        drop(kept);
        if !wanted.is_empty() {
            self.keep(wanted);
        }
    }

    fn keep(&self, wanted: HashSet<u64>) {
        let mut kept = self.kept.borrow_mut();
        if kept.len() + wanted.len() > KEPT_NAMES {
            kept.clear();
        }
        for hash in wanted {
            let found = match &self.backing {
                Backing::None => Vec::new(),
                Backing::Db(store) => store.read_rules(hash).unwrap_or_default(),
                Backing::Memory(index) => index
                    .rules
                    .get(&hash)
                    .map(|rules| {
                        rules
                            .iter()
                            .map(|rule| Rule {
                                suffix: rule.suffix.clone(),
                                windows: rule.windows,
                                arguments: rule.arguments.clone(),
                                game: rule.game.clone(),
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            };
            kept.insert(hash, found.into_boxed_slice());
        }
    }

    pub(super) fn steam_games(&self, ids: &HashSet<u64>) -> HashMap<u64, Arc<GameInfo>> {
        let mut found = HashMap::new();
        for &id in ids {
            let game = match &self.backing {
                Backing::None => None,
                Backing::Db(store) => store.read_steam(id),
                Backing::Memory(index) => index.steam.get(&id).cloned(),
            };
            if let Some(game) = game {
                found.insert(id, game);
            }
        }
        found
    }

    pub(super) fn matches(
        &self,
        path: &str,
        args: &[std::ffi::OsString],
        windows: bool,
    ) -> Option<Arc<GameInfo>> {
        if cfg!(target_os = "macos") && !windows {
            return self.matches_macos(path, args);
        }
        let path = normalize(path, windows);
        self.match_path(&path, args, windows)
    }

    fn matches_macos(&self, path: &str, args: &[std::ffi::OsString]) -> Option<Arc<GameInfo>> {
        let path = normalize(path, true);
        self.match_path(&path, args, false).or_else(|| {
            let end = path.find(".app/")? + 4;
            self.match_path(&path[..end], args, false)
        })
    }

    fn match_path(
        &self,
        path: &str,
        args: &[std::ffi::OsString],
        windows: bool,
    ) -> Option<Arc<GameInfo>> {
        let hash = name_hash(&path.rsplit('/').next()?.to_lowercase());
        self.names.binary_search(&hash).ok()?;
        if !self.kept.borrow().contains_key(&hash) {
            self.keep(HashSet::from([hash]));
        }
        self.kept
            .borrow()
            .get(&hash)?
            .iter()
            .find(|rule| {
                rule.windows == windows
                    && suffix_matches(path, &rule.suffix)
                    && rule
                        .arguments
                        .as_ref()
                        .is_none_or(|expected| arguments_match(args, expected))
            })
            .map(|rule| rule.game.clone())
    }

    pub(super) fn needs_arguments(&self, path: &str) -> bool {
        let file = path
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(path)
            .to_lowercase();
        self.with_arguments.binary_search(&name_hash(&file)).is_ok()
    }

    pub(super) fn rule_count(&self) -> usize {
        self.rules
    }
}

fn dedup_sorted(hashes: &mut Vec<u64>) {
    hashes.sort_unstable();
    hashes.dedup();
    hashes.shrink_to_fit();
}

fn file_names(path: &str, windows: bool) -> impl Iterator<Item = String> {
    let path = normalize(path, windows || cfg!(target_os = "macos"));
    let bundle = (cfg!(target_os = "macos") && !windows)
        .then(|| {
            let end = path.find(".app/")? + 4;
            path[..end].rsplit('/').next().map(str::to_lowercase)
        })
        .flatten();
    path.rsplit('/')
        .next()
        .map(str::to_lowercase)
        .into_iter()
        .chain(bundle)
}

pub(super) fn normalize(path: &str, windows: bool) -> String {
    let mut path = path.replace('\\', "/");
    if windows {
        if let Some(rest) = path.strip_prefix("//?/UNC/") {
            path = format!("//{rest}");
        } else if path.starts_with("//?/") {
            path.drain(..4);
        }
        path.to_lowercase()
    } else {
        path
    }
}

fn suffix_matches(path: &str, suffix: &str) -> bool {
    path == suffix
        || path
            .strip_suffix(suffix)
            .is_some_and(|prefix| prefix.ends_with('/'))
}

fn arguments_match(args: &[std::ffi::OsString], expected: &str) -> bool {
    if args
        .iter()
        .any(|arg| arg.to_string_lossy().contains(expected))
    {
        return true;
    }
    let mut command = String::new();
    for arg in args {
        if !command.is_empty() {
            command.push(' ');
        }
        command.push_str(&arg.to_string_lossy());
    }
    command.contains(expected)
}

/// What asking for the list again found.
pub(super) enum Refreshed {
    Unchanged,
    New(Catalog),
}

/// Downloads and compacts Discord's `/games/detectable` response into `fjall`,
/// replacing the stored index only once the whole download proves valid.
pub(super) async fn refresh(
    api: &Api,
    target: Option<StoreTarget>,
    revalidate: bool,
) -> Result<Refreshed> {
    let (temp, target, etag) = tokio::task::spawn_blocking(move || -> Result<_> {
        let temp = tempfile::NamedTempFile::new()?;
        let etag = if revalidate {
            target
                .as_ref()
                .and_then(|t| GameStore::open(t).ok().flatten())
                .and_then(|store| store.read_meta())
                .and_then(|meta| meta.etag)
                .filter(|etag| etag.len() <= 256)
        } else {
            None
        };
        Ok((temp, target, etag))
    })
    .await??;
    let answer = tokio::time::timeout(
        Duration::from_secs(30),
        api.detectable_games(temp.reopen()?, etag.as_deref()),
    )
    .await??;
    tokio::task::spawn_blocking(move || -> Result<_> {
        match answer {
            GameList::Unchanged => {
                if let Some(target) = &target
                    && let Some(store) = GameStore::open(target)?
                    && let Some(mut meta) = store.read_meta()
                {
                    meta.updated_secs = now_secs();
                    store.write_meta(&meta)?;
                }
                Ok(Refreshed::Unchanged)
            }
            GameList::Written(etag) => {
                let catalog = compact(temp.path(), target.as_ref(), etag)?;
                Ok(Refreshed::New(catalog))
            }
        }
    })
    .await?
}

fn compact(source: &Path, target: Option<&StoreTarget>, etag: Option<String>) -> Result<Catalog> {
    let mut names = Vec::new();
    let mut with_arguments = Vec::new();
    let mut rule_count = 0;
    let mut rules_by_hash: HashMap<u64, Vec<StoredRule>> = HashMap::new();
    let mut steam_by_id: HashMap<u64, StoredGame> = HashMap::new();
    let count = read_json_games(open_file(source)?, |game| {
        let game_id = game.id.as_deref().and_then(|id| id.parse().ok());
        for sku in &game.third_party_skus {
            if let Some(id) = sku.id.as_deref().and_then(|id| id.parse().ok()) {
                steam_by_id.entry(id).or_insert_with(|| StoredGame {
                    id: game_id,
                    name: game.name.to_string(),
                });
            }
        }
        for exe in &game.executables {
            let Some((suffix, file)) = exe.rule() else {
                continue;
            };
            let hash = name_hash(&file);
            names.push(hash);
            if exe.arguments.is_some() {
                with_arguments.push(hash);
            }
            rule_count += 1;
            rules_by_hash.entry(hash).or_default().push(StoredRule {
                suffix,
                windows: exe.os == "win32",
                arguments: exe.arguments.clone(),
                game_id,
                game_name: game.name.to_string(),
            });
        }
        Ok(())
    })
    .context("invalid game catalogue")?;
    ensure!(count > 0, "game catalogue contains no supported games");
    dedup_sorted(&mut names);
    dedup_sorted(&mut with_arguments);

    if let Some(target) = target
        && let Some(store) = GameStore::open(target)?
    {
        let meta = CatalogMeta {
            names: names.clone(),
            with_arguments: with_arguments.clone(),
            rules: rule_count,
            updated_secs: now_secs(),
            etag,
        };
        store.replace_all(&meta, &rules_by_hash, &steam_by_id)?;
        return Ok(Catalog {
            backing: Backing::Db(store),
            names,
            with_arguments,
            rules: rule_count,
            kept: RefCell::new(HashMap::new()),
        });
    }

    let index = MemoryIndex {
        rules: rules_by_hash
            .into_iter()
            .map(|(h, v)| (h, v.into_iter().map(Rule::from_stored).collect()))
            .collect(),
        steam: steam_by_id
            .into_iter()
            .map(|(id, g)| (id, GameInfo::from_stored(g)))
            .collect(),
    };
    Ok(Catalog {
        backing: Backing::Memory(Arc::new(index)),
        names,
        with_arguments,
        rules: rule_count,
        kept: RefCell::new(HashMap::new()),
    })
}
