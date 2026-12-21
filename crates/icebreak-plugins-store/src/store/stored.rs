use super::*;

impl Store {
    /// Where a lock entry's files are.
    ///
    /// The store is content-addressed by a digest the lock file records; the
    /// module's is the one that has to be checked, so it is tried first, and the
    /// manifest's digest is accepted for a layout that names the directory after
    /// it.
    pub(super) fn store_dir(&self, entry: &LockEntry) -> Option<PathBuf> {
        // The installer names the directory, so this reads it rather than
        // guessing: the address is over the module and manifest together, and
        // one digest alone doesn't give it. The digests stay as a fallback for
        // lock files written before the address was recorded.
        let candidates = [&entry.store, &entry.module_sha256, &entry.manifest_sha256];
        candidates
            .into_iter()
            .filter(|sha| !sha.is_empty())
            .map(|sha| self.root.join(STORE).join(sha.to_ascii_lowercase()))
            .find(|directory| directory.join(MANIFEST_FILE).is_file())
    }

    /// The verified module a lock entry and its manifest describe.
    ///
    /// The digest is checked here rather than when the file was installed,
    /// because the file on disk is what runs: an update that wrote half a
    /// module, or anything else that changed it, is caught before the helper
    /// ever opens it.
    pub fn module(&self, entry: &LockEntry, manifest: &PluginManifest) -> Result<Module, String> {
        let Some(entry_path) = manifest.entry.as_deref() else {
            return Err("it has no module to run".to_owned());
        };
        if entry.module_sha256.is_empty() {
            // Without a recorded digest there is nothing to check the file
            // against, and an unchecked module is one this build doesn't run.
            return Err("the lock file records no digest for its module".to_owned());
        }
        let directory = self
            .store_dir(entry)
            .ok_or_else(|| "its files are missing from the plugin store".to_owned())?;
        let relative = manifest
            .resolve(entry_path)
            .ok_or_else(|| "its module is named outside its own directory".to_owned())?;
        let expected = entry.module_sha256.to_ascii_lowercase();
        let path = directory.join(relative);
        let mut module = Module {
            path,
            sha: expected.clone(),
            memory_pages: manifest.limits.memory_pages,
            stamp: Stamp::default(),
        };
        module.stamp = Stamp::of(&module.path)?;
        let digest = digest(&module.path)?;
        if digest != expected {
            return Err(format!(
                "its module isn't the one that was installed: {expected} was expected, {digest} is there"
            ));
        }
        Ok(module)
    }

    /// Checks that a module is still the file it was when it was verified,
    /// hashing it again only if it changed.
    pub fn recheck(&self, module: &Module) -> Result<(), String> {
        let stamp = Stamp::of(&module.path)?;
        if stamp == module.stamp {
            return Ok(());
        }
        let digest = digest(&module.path)?;
        if digest != module.sha {
            return Err(format!(
                "its module changed on disk: {} was verified, {digest} is there",
                module.sha
            ));
        }
        Ok(())
    }

    /// One key of a plugin's storage.
    pub fn storage_get(&mut self, plugin: &PluginId, key: &str) -> Option<Value> {
        self.stored(plugin).values.get(key).cloned()
    }

    /// Everything a plugin keeps, and the bytes it takes as JSON: what the
    /// helper is handed to answer the plugin's reads itself.
    pub fn storage_all(&mut self, plugin: &PluginId) -> (BTreeMap<String, Value>, u64) {
        let stored = self.stored(plugin);
        (stored.values.clone(), stored.bytes)
    }

    /// Stores one key, refusing a write that would take the plugin past its
    /// manifest's storage limit.
    pub fn storage_set(
        &mut self,
        plugin: &PluginId,
        key: &str,
        value: Value,
        cap: u64,
    ) -> Result<(), String> {
        let stored = self.stored(plugin);
        let added = json_len(&value);
        let kept = stored.values.get(key).map(json_len).unwrap_or(0);
        let after = stored.bytes.saturating_sub(kept).saturating_add(added);
        if after > cap {
            return Err(format!(
                "this plugin's storage holds {cap} bytes, and that would make it {after}"
            ));
        }
        stored.values.insert(key.to_owned(), value);
        stored.bytes = after;
        stored.dirty = true;
        if self.dirty_since.is_none() {
            self.dirty_since = Some(Instant::now());
        }
        Ok(())
    }

    /// Removes one key, which is not an error when it was never there.
    pub fn storage_delete(&mut self, plugin: &PluginId, key: &str) -> Result<(), String> {
        let stored = self.stored(plugin);
        if let Some(value) = stored.values.remove(key) {
            stored.bytes = stored.bytes.saturating_sub(json_len(&value));
            stored.dirty = true;
            if self.dirty_since.is_none() {
                self.dirty_since = Some(Instant::now());
            }
        }
        Ok(())
    }

    /// Forgets every key a plugin holds; written with the next save, as a
    /// delete is.
    pub fn storage_clear(&mut self, plugin: &PluginId) {
        let stored = self.stored(plugin);
        if stored.values.is_empty() {
            return;
        }
        stored.values.clear();
        stored.bytes = 0;
        stored.dirty = true;
        if self.dirty_since.is_none() {
            self.dirty_since = Some(Instant::now());
        }
    }

    /// The keys a plugin holds, optionally under a prefix.
    pub fn storage_list(&mut self, plugin: &PluginId, prefix: &str) -> Vec<String> {
        self.stored(plugin)
            .values
            .keys()
            .filter(|key| key.starts_with(prefix))
            .cloned()
            .collect()
    }

    /// A plugin's settings: what the person set, over the manifest's defaults.
    ///
    /// The file is read on each call rather than cached, so a setting changed in
    /// the plugin's page is the one the plugin sees on its next question, and a
    /// plugin that never asks costs nothing.
    pub fn settings(&self, plugin: &PluginId, manifest: &PluginManifest) -> Value {
        let mut settings = serde_json::Map::new();
        for setting in &manifest.settings {
            settings.insert(setting.key.clone(), setting.default.clone());
        }
        let path = self.data_dir(plugin).join(SETTINGS);
        // What was saved and isn't written yet is the setting already.
        let loaded = if let Some(held) = crate::pending::pending(&path) {
            Some(held)
        } else {
            match fs::read_to_string(&path) {
                Ok(text) => match toml::from_str::<Value>(&text) {
                    Ok(value) => Some(value),
                    Err(error) => {
                        tracing::warn!(%plugin, %error, "the settings file isn't TOML");
                        None
                    }
                },
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                Err(error) => {
                    tracing::warn!(%plugin, %error, "could not read the settings file");
                    None
                }
            }
        };
        if let Some(value) = loaded {
            match value {
                Value::Object(set) => {
                    for (key, value) in set {
                        // Only settings the manifest declares: the file belongs
                        // to the page, and a plugin asking for a key it never
                        // declared gets nothing.
                        if settings.contains_key(&key) {
                            settings.insert(key, value);
                        }
                    }
                }
                _ => tracing::warn!(%plugin, "the settings file isn't a table"),
            }
        }
        Value::Object(settings)
    }

    /// Writes the storage of every plugin that changed, if the newest change is
    /// old enough to be worth a flush.
    pub fn flush_due(&mut self, now: Instant) {
        let due = match self.pending_save() {
            Some(at) => now >= at,
            None => false,
        };
        if due {
            self.flush();
        }
    }

    /// When unwritten storage should be written, if any is waiting.
    ///
    /// The bridge needs this to set a deadline: a save with nothing else due
    /// would otherwise wait for the next event, and the last change before an
    /// exit is the one worth keeping.
    pub fn pending_save(&self) -> Option<Instant> {
        self.dirty_since.map(|since| since + SAVE_DEBOUNCE)
    }

    /// Writes every plugin's storage that changed, now.
    pub fn flush(&mut self) {
        self.dirty_since = None;
        if !self.storage.values().any(|stored| stored.dirty) {
            return;
        }
        let kv = match self.kv(true) {
            Ok(Some(kv)) => kv,
            Ok(None) => return,
            Err(error) => {
                tracing::warn!(%error, "could not open the plugin storage database");
                return;
            }
        };
        for (plugin, stored) in &mut self.storage {
            if !stored.dirty {
                continue;
            }
            match kv.save_plugin(plugin, &stored.values) {
                // Marked clean only once the batch is committed, so a failed
                // write is tried again on the next flush rather than lost.
                Ok(()) => stored.dirty = false,
                Err(error) => tracing::warn!(%plugin, %error, "could not save a plugin's storage"),
            }
        }
    }

    /// Where `lock.toml` is, for a reader that checks whether it changed
    /// before reading it again.
    pub fn lock_path(&self) -> PathBuf {
        self.root.join(LOCK)
    }

    /// Where one plugin's settings are kept, for the same check.
    pub fn settings_path(&self, plugin: &PluginId) -> PathBuf {
        self.data_dir(plugin).join(SETTINGS)
    }

    pub fn data_dir(&self, plugin: &PluginId) -> PathBuf {
        self.root.join(DATA).join(plugin.as_str())
    }

    /// A plugin's storage, read from disk the first time it is asked for.
    pub(super) fn stored(&mut self, plugin: &PluginId) -> &mut Stored {
        if !self.storage.contains_key(plugin) {
            let mut stored = Stored::default();
            match self.kv(false) {
                Ok(Some(kv)) => match kv.load_plugin(plugin) {
                    Ok(values) => stored = Stored::new(values),
                    Err(error) => {
                        tracing::warn!(%plugin, %error, "could not read a plugin's storage");
                    }
                },
                Ok(None) => {}
                Err(error) => {
                    tracing::warn!(%plugin, %error, "could not open the plugin storage database");
                }
            }
            self.storage.insert(plugin.clone(), stored);
        }
        self.storage.get_mut(plugin).expect("just inserted")
    }
}

/// One plugin's storage, in memory until it is written.
#[derive(Default)]
pub(super) struct Stored {
    pub(super) values: BTreeMap<String, Value>,
    /// The bytes its values take as JSON, kept as they change so a write never
    /// has to measure the whole store.
    pub(super) bytes: u64,
    pub(super) dirty: bool,
}

impl Stored {
    pub(super) fn new(values: BTreeMap<String, Value>) -> Self {
        let bytes = values.values().map(json_len).sum();
        Stored {
            values,
            bytes,
            dirty: false,
        }
    }
}

/// A module in the store, verified against the digest the lock file records.
#[derive(Clone, Debug)]
pub struct Module {
    pub path: PathBuf,
    /// The SHA-256 of the file that was verified, in lowercase hex.
    pub sha: String,
    /// Pages of guest memory, 64 KiB each.
    pub memory_pages: u32,
    /// The file as it was when it was hashed, so a check before each load is a
    /// stat rather than another pass over 8 MiB.
    pub(super) stamp: Stamp,
}

#[cfg(test)]
impl Module {
    /// A module that was never on disk, for tests about everything else.
    pub(crate) fn stub() -> Module {
        Module {
            path: PathBuf::new(),
            sha: String::new(),
            memory_pages: 0,
            stamp: Stamp::default(),
        }
    }
}

/// A file's size and modification time, which is what changes when it is
/// replaced.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Stamp {
    pub(super) len: u64,
    pub(super) modified: Option<SystemTime>,
}

impl Stamp {
    pub(super) fn of(path: &Path) -> Result<Stamp, String> {
        let metadata = fs::metadata(path)
            .map_err(|error| format!("could not read {}: {error}", path.display()))?;
        Ok(Stamp {
            len: metadata.len(),
            modified: metadata.modified().ok(),
        })
    }
}

/// The SHA-256 of some bytes, in lowercase hex: what the lock file records as
/// `module_sha256`, and what a registry's entry pins.
pub fn sha256(bytes: &[u8]) -> String {
    hex(Sha256::digest(bytes).as_slice())
}

/// The SHA-256 of a file, in lowercase hex, read in chunks.
pub(super) fn digest(path: &Path) -> Result<String, String> {
    let mut file = fs::File::open(path)
        .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut chunk = vec![0u8; HASH_CHUNK];
    loop {
        let read = file
            .read(&mut chunk)
            .map_err(|error| format!("could not read {}: {error}", path.display()))?;
        if read == 0 {
            break;
        }
        hasher.update(&chunk[..read]);
    }
    Ok(hex(&hasher.finalize()))
}

/// Lowercase hex, which is how the lock file writes a digest.
pub(super) fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(char::from_digit(u32::from(byte >> 4), 16).unwrap_or('0'));
        out.push(char::from_digit(u32::from(byte & 0xf), 16).unwrap_or('0'));
    }
    out
}

/// The number of bytes a value takes as JSON, counted as it would be written
/// into a sink that keeps the count and nothing else.
///
/// `None` when the value can't be serialized, which means it can't be written
/// either. The application measures what a plugin may keep this way too, so the
/// two sides of one store agree on what a value costs.
pub fn json_bytes(value: &impl serde::Serialize) -> Option<u64> {
    let mut counted = Counted::default();
    serde_json::to_writer(&mut counted, value).ok()?;
    Some(counted.0)
}

/// What [`json_bytes`] writes into: the length of the bytes, kept, and the
/// bytes themselves dropped as they arrive.
#[derive(Default)]
pub(super) struct Counted(pub(super) u64);

impl std::io::Write for Counted {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0 += bytes.len() as u64;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A value's size as JSON.
pub(super) fn json_len(value: &Value) -> u64 {
    // A value that can't be serialized can't be written either, so measuring it
    // as nothing only makes the cap optimistic by one key's worth. It is counted
    // rather than written: a store's value is written once, by the file that
    // holds it, and a copy of it to measure it would be dropped right after.
    json_bytes(value).unwrap_or(0)
}

/// Writes a file and flushes it to the disk, so what a later rename makes
/// visible is bytes that are already there.
/// One digest over a package's assets, by name and content, or nothing for a
/// package that carries none.
pub(super) fn assets_digest(assets: &[(String, Vec<u8>)]) -> Option<String> {
    if assets.is_empty() {
        return None;
    }
    let mut sorted: Vec<&(String, Vec<u8>)> = assets.iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    let mut digest = Sha256::new();
    for (name, bytes) in sorted {
        digest.update(name.as_bytes());
        digest.update(b"=");
        digest.update(sha256(bytes).as_bytes());
        digest.update(b";");
    }
    Some(hex(&digest.finalize()))
}

/// Where a package's module and icon go inside its store directory: the paths
/// its own manifest names, or the ones this side would pick when it names none.
pub(super) fn names(package: &Package) -> (PathBuf, PathBuf) {
    let manifest = match PluginManifest::parse(&package.manifest) {
        Ok(manifest) => manifest,
        // A manifest that can't be read is refused when the registry reads it;
        // the bytes still go where a plugin with no module named would expect.
        Err(_) => return (PathBuf::from(MODULE_FILE), PathBuf::from(ICON_FILE)),
    };
    let module = manifest
        .entry
        .as_ref()
        .and_then(|entry| manifest.resolve(entry))
        .unwrap_or_else(|| PathBuf::from(MODULE_FILE));
    let icon = manifest
        .icon
        .as_ref()
        .and_then(|icon| manifest.resolve(icon))
        .unwrap_or_else(|| PathBuf::from(ICON_FILE));
    (module, icon)
}
