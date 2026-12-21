use super::*;

/// Inspects a standalone `fjall` game cache directory (used by integration tests).
pub fn inspect_cache(path: &Path) -> Option<(usize, Option<String>)> {
    let store = GameStore::open_standalone(path).ok()?;
    let meta = store.read_meta()?;
    Some((meta.rules, meta.etag))
}

impl Catalog {
    /// Opens an existing `fjall`-backed catalogue and returns its age.
    pub(in super::super) fn load_store(target: &StoreTarget) -> Option<(Self, Option<Duration>)> {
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
    pub(in super::super) fn read(path: &Path) -> Result<Self> {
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

    pub(in super::super) fn prepare<'a>(&self, paths: impl IntoIterator<Item = (&'a str, bool)>) {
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

    pub(super) fn keep(&self, wanted: HashSet<u64>) {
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

    pub(in super::super) fn steam_games(&self, ids: &HashSet<u64>) -> HashMap<u64, Arc<GameInfo>> {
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

    pub(in super::super) fn matches(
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

    pub(super) fn matches_macos(
        &self,
        path: &str,
        args: &[std::ffi::OsString],
    ) -> Option<Arc<GameInfo>> {
        let path = normalize(path, true);
        self.match_path(&path, args, false).or_else(|| {
            let end = path.find(".app/")? + 4;
            self.match_path(&path[..end], args, false)
        })
    }

    pub(super) fn match_path(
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

    pub(in super::super) fn needs_arguments(&self, path: &str) -> bool {
        let file = path
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(path)
            .to_lowercase();
        self.with_arguments.binary_search(&name_hash(&file)).is_ok()
    }

    pub(in super::super) fn rule_count(&self) -> usize {
        self.rules
    }
}

pub(super) fn dedup_sorted(hashes: &mut Vec<u64>) {
    hashes.sort_unstable();
    hashes.dedup();
    hashes.shrink_to_fit();
}

pub(super) fn file_names(path: &str, windows: bool) -> impl Iterator<Item = String> {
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

pub(in super::super) fn normalize(path: &str, windows: bool) -> String {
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

pub(super) fn suffix_matches(path: &str, suffix: &str) -> bool {
    path == suffix
        || path
            .strip_suffix(suffix)
            .is_some_and(|prefix| prefix.ends_with('/'))
}

pub(super) fn arguments_match(args: &[std::ffi::OsString], expected: &str) -> bool {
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
pub(in super::super) enum Refreshed {
    Unchanged,
    New(Catalog),
}

/// Downloads and compacts Discord's `/games/detectable` response into `fjall`,
/// replacing the stored index only once the whole download proves valid.
pub(in super::super) async fn refresh(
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

pub(super) fn compact(
    source: &Path,
    target: Option<&StoreTarget>,
    etag: Option<String>,
) -> Result<Catalog> {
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
