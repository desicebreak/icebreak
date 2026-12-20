use super::*;

impl Store {
    /// Points at `<data>/plugins`, creating nothing: an Icebreak with no plugins
    /// must not leave an empty directory behind for the looks of it.
    pub fn open(data_dir: &Path) -> Result<Store> {
        Ok(Store {
            root: data_dir.join("plugins"),
            kv: None,
            storage: BTreeMap::new(),
            dirty_since: None,
        })
    }

    /// Opens (or returns the cached handle for) `<data>/plugins/kv.db`.
    pub(super) fn kv(&mut self, create: bool) -> Result<Option<Arc<PluginKv>>> {
        if let Some(kv) = &self.kv {
            return Ok(Some(Arc::clone(kv)));
        }
        let opened = crate::kv::open(&self.root, create)?;
        if let Some(kv) = &opened {
            self.kv = Some(Arc::clone(kv));
        }
        Ok(opened)
    }

    /// The plugin directory this store reads.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// What the lock file says is installed. A missing file is nothing
    /// installed, which is what an Icebreak that never met a plugin has.
    pub fn lock(&self) -> Result<Lock> {
        let path = self.root.join(LOCK);
        let lock = self.lock_json()?;
        serde_json::from_value(lock)
            .with_context(|| format!("{} isn't a lock file", path.display()))
    }

    /// The lock file as a structured value, which is how it is edited rather
    /// than parsed into this module's own types and printed back, so fields
    /// another part of the plugin system adds survive an install as well as a
    /// toggle.
    ///
    /// A version this build can't read is refused here, before anything is
    /// written to it.
    pub(super) fn lock_json(&self) -> Result<Value> {
        let path = self.root.join(LOCK);
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(serde_json::json!({ "version": LOCK_VERSION, "plugins": {} }));
            }
            Err(error) => {
                return Err(error).with_context(|| format!("could not read {}", path.display()));
            }
        };
        let lock: Value = toml::from_str(&text)
            .with_context(|| format!("{} isn't a lock file", path.display()))?;
        let version = lock.get("version").and_then(Value::as_u64).unwrap_or(0);
        if version > u64::from(LOCK_VERSION) {
            anyhow::bail!(
                "{} is a version {version} lock file and this build reads version {LOCK_VERSION}; \
                 update Icebreak rather than forgetting what is installed",
                path.display(),
            );
        }
        Ok(lock)
    }

    /// Writes a checked package into `store/` and `lock.toml`: the current
    /// version becomes the previous one, which Roll back returns to, and the
    /// one before that is dropped.
    pub fn install(&mut self, package: &Package) -> Result<()> {
        let id = package.id.as_str();
        // Digests are read through a borrow: a module is up to 64 MiB, and this
        // is the one pass over it that isn't the write itself.
        let module_sha256 = sha256(&package.module);
        let manifest_sha256 = sha256(package.manifest.as_bytes());
        // The directory a version lives in is named after both, because both
        // decide what runs. Naming it after the module alone would let a
        // manifest-only update — the way a plugin asks for a new permission —
        // land in the same directory as the version it replaces, where the old
        // manifest would be read beside the new pin.
        // A package's assets decide what it shows and plays, so they are part
        // of the address too; a package with none keeps the address it always
        // had.
        let assets_sha256 = assets_digest(&package.assets);
        let address = {
            let mut digest = Sha256::new();
            digest.update(module_sha256.as_bytes());
            digest.update(b":");
            digest.update(manifest_sha256.as_bytes());
            if let Some(assets) = &assets_sha256 {
                digest.update(b":");
                digest.update(assets.as_bytes());
            }
            hex(&digest.finalize())
        };

        let mut lock = self.lock_json()?;
        let installed = lock
            .get("plugins")
            .and_then(Value::as_object)
            .and_then(|plugins| plugins.get(id))
            .cloned();
        if let Some(entry) = &installed {
            // One id, one install: two folders of a monorepo that declare the
            // same id are refused rather than overwriting each other, which is
            // how a copied template escapes review.
            let source = entry.get("source").and_then(Value::as_str).unwrap_or("");
            let path = entry.get("path").and_then(Value::as_str).unwrap_or("");
            if source != package.source || path != package.path {
                anyhow::bail!("another plugin already uses {id}");
            }
        }
        // A person's choice of whether it is on survives an update.
        let enabled = installed
            .as_ref()
            .and_then(|entry| entry.get("enabled"))
            .and_then(Value::as_bool)
            .unwrap_or(false);

        let mut entry = serde_json::json!({
            "source": package.source,
            "path": package.path,
            "ref": package.reference,
            "rev": package.rev,
            "origin": "url",
            "store": address,
            "module_sha256": module_sha256,
            "manifest_sha256": manifest_sha256,
            "enabled": enabled,
        });
        if let (Some(assets), Some(object)) = (&assets_sha256, entry.as_object_mut()) {
            object.insert("assets_sha256".to_owned(), Value::String(assets.clone()));
        }
        if let Some(installed) = installed {
            // The version being replaced keeps its fields, since it is what a
            // roll back returns to, but not its own previous one: only two
            // versions stay in `store/`, and neither is two deep.
            let mut previous = installed;
            if let Some(object) = previous.as_object_mut() {
                object.remove("previous");
            }
            if let Some(object) = entry.as_object_mut() {
                object.insert("previous".to_owned(), previous);
            }
        }

        let before = lock_dirs(&self.root, &lock);
        self.write_version(package, &address)?;
        lock.get_mut("plugins")
            .and_then(Value::as_object_mut)
            .context("the lock file's plugins aren't an object")?
            .insert(id.to_owned(), entry);

        if let Err(error) = self.write_lock(&lock) {
            // No entry names the version that was just written, so nobody could
            // load it, update it or uninstall it: remove it rather than leave
            // the store holding files no lock entry mentions. A directory the
            // lock file already named is another version's and stays.
            let directory = self.root.join(STORE).join(&address);
            if !before.contains(&directory)
                && let Err(removal) = remove_all(&directory)
            {
                tracing::warn!(%removal, "could not remove a version no lock entry names");
            }
            return Err(error);
        }
        self.prune(&before, &lock);
        Ok(())
    }

    /// Goes back to the version the last install replaced.
    pub fn roll_back(&mut self, plugin: &PluginId) -> Result<()> {
        let mut lock = self.lock_json()?;
        let entry = lock
            .get_mut("plugins")
            .and_then(Value::as_object_mut)
            .and_then(|plugins| plugins.get_mut(plugin.as_str()))
            .with_context(|| format!("{plugin} isn't installed"))?;
        let previous = entry
            .get("previous")
            .filter(|value| !value.is_null())
            .cloned()
            .with_context(|| format!("{plugin} has no previous version to roll back to"))?;
        // The version that is current becomes the one a roll back returns to,
        // so rolling back twice undoes the first: the files of both are already
        // in the store, and this is only which of them the lock file names.
        let mut replaced = entry.clone();
        if let Some(object) = replaced.as_object_mut() {
            object.remove("previous");
        }
        let mut rolled = previous;
        let object = rolled.as_object_mut().with_context(|| {
            format!("the version {plugin} keeps to roll back to isn't a lock entry")
        })?;
        // A roll back is about the code it runs, not about whether the person
        // wants it on, so the switch stays where they left it.
        if let Some(enabled) = entry.get("enabled").cloned() {
            object.insert("enabled".to_owned(), enabled);
        }
        object.insert("previous".to_owned(), replaced);
        *entry = rolled;
        self.write_lock(&lock)
    }

    /// Removes a plugin's files and its lock entry; `delete_data` also removes
    /// `data/<id>/` (its settings) and its stored key-value entries.
    pub fn uninstall(&mut self, plugin: &PluginId, delete_data: bool) -> Result<()> {
        let mut lock = self.lock_json()?;
        let before = lock_dirs(&self.root, &lock);
        lock.get_mut("plugins")
            .and_then(Value::as_object_mut)
            .context("the lock file's plugins aren't an object")?
            .remove(plugin.as_str())
            .with_context(|| format!("{plugin} isn't installed"))?;
        // The entry goes first: a `store/` directory no entry names is found by
        // the next install, while an entry whose files are gone is a plugin that
        // fails to load on every start from now on.
        self.write_lock(&lock)?;
        self.prune(&before, &lock);
        if delete_data {
            remove_all(&self.data_dir(plugin))?;
            if let Some(kv) = self.kv(false)? {
                kv.delete_plugin(plugin)?;
            }
            // Storage read into memory goes too, or the next flush would write
            // it back into the store that was just cleared.
            self.storage.remove(plugin);
        }
        Ok(())
    }

    /// Writes the lock file, in one step, so a reader sees the old entries or
    /// the new ones.
    pub(super) fn write_lock(&self, lock: &Value) -> Result<()> {
        let path = self.root.join(LOCK);
        let text = toml::to_string_pretty(lock).context("could not write the lock file")?;
        write_atomically(&path, text.as_bytes())
    }

    /// Writes one version's files, addressed by the module's digest, in a
    /// directory that is renamed into place once its bytes are on disk: a
    /// `store/` directory that is there is whole, so nothing ever runs half a
    /// module.
    /// Writes one version at `address`, which names the module and the manifest
    /// together: the same address is the same bytes, so an install that finds it
    /// already there has nothing to do.
    pub(super) fn write_version(&self, package: &Package, address: &str) -> Result<()> {
        let store = self.root.join(STORE);
        fs::create_dir_all(&store)
            .with_context(|| format!("could not create {}", store.display()))?;
        let directory = store.join(address);
        // At the names its manifest gives them, not names of this side's
        // choosing: `module` reads `manifest.luau` beside `manifest.toml`, so a
        // plugin whose module is `ping.luau` has to find a `ping.luau` there.
        let (module_name, icon_name) = names(package);
        if directory.join(MANIFEST_FILE).is_file()
            && directory.join(&module_name).is_file()
            && (package.icon.is_none() || directory.join(&icon_name).is_file())
            && package
                .assets
                .iter()
                .all(|(name, _)| directory.join(ASSETS).join(name).is_file())
        {
            // Content-addressed: this address is these bytes and every file they
            // name is here, so the version is complete. Keep it, and leave
            // whichever entry names it alone. One missing a file was written by
            // a build that named them differently, and is rewritten rather than
            // left to fail the way it did.
            return Ok(());
        }
        // Named after what is being written, so an install that failed partway
        // leaves one directory the next attempt at the same version reuses.
        let temporary = store.join(format!(".{address}.tmp"));
        remove_all(&temporary)?;
        fs::create_dir_all(&temporary)
            .with_context(|| format!("could not create {}", temporary.display()))?;
        write_file(&temporary.join(MANIFEST_FILE), package.manifest.as_bytes())?;
        if let Some(parent) = temporary.join(&module_name).parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("could not create {}", parent.display()))?;
        }
        write_file(&temporary.join(&module_name), &package.module)?;
        if let Some(icon) = &package.icon {
            if let Some(parent) = temporary.join(&icon_name).parent() {
                fs::create_dir_all(parent)
                    .with_context(|| format!("could not create {}", parent.display()))?;
            }
            write_file(&temporary.join(&icon_name), icon)?;
        }
        if !package.assets.is_empty() {
            // Under the names the manifest gives them, which are keys of a few
            // plain characters and never a path, so none can land outside.
            let assets = temporary.join(ASSETS);
            fs::create_dir_all(&assets)
                .with_context(|| format!("could not create {}", assets.display()))?;
            for (name, bytes) in &package.assets {
                anyhow::ensure!(
                    icebreak_plugin_api::assets::name_ok(name),
                    "`{name}` isn't a name an asset may have"
                );
                write_file(&assets.join(name), bytes)?;
            }
        }
        // The files are flushed, and then their names, before the directory is
        // renamed: a version that appears in `store/` survives a power cut.
        sync_dir(&temporary)?;
        if directory.is_dir() {
            // There, but not whole: replace it.
            remove_all(&directory)?;
        }
        fs::rename(&temporary, &directory)
            .with_context(|| format!("could not write {}", directory.display()))?;
        sync_dir(&store)
    }

    /// Removes the `store/` directories the lock file no longer names: the
    /// version before the one kept to roll back to, or an uninstalled plugin's.
    pub(super) fn prune(&self, before: &[PathBuf], lock: &Value) {
        let after = lock_dirs(&self.root, lock);
        for directory in before.iter().filter(|directory| !after.contains(directory)) {
            if let Err(error) = remove_all(directory) {
                // What was asked for is written; a directory left behind is a
                // few MiB of garbage, not a failed install.
                tracing::warn!(%error, "could not remove a version from the plugin store");
            }
        }
    }

    /// Records that a plugin is on or off, leaving the rest of the lock file's
    /// text alone.
    ///
    /// The lock file is written by whatever installs plugins, so it is edited
    /// structurally rather than parsed into this module's own types and printed
    /// back: fields another part of the plugin system adds must survive a
    /// toggle.
    pub fn set_enabled(&self, plugin: &PluginId, enabled: bool) -> Result<()> {
        let path = self.root.join(LOCK);
        let text = fs::read_to_string(&path)
            .with_context(|| format!("could not read {}", path.display()))?;
        let mut lock: Value = toml::from_str(&text)
            .with_context(|| format!("{} isn't a lock file", path.display()))?;
        let entry = lock
            .get_mut("plugins")
            .and_then(Value::as_object_mut)
            .and_then(|plugins| plugins.get_mut(plugin.as_str()))
            .and_then(Value::as_object_mut)
            .with_context(|| format!("{} isn't in the lock file", plugin))?;
        entry.insert("enabled".to_owned(), Value::Bool(enabled));
        let text = toml::to_string_pretty(&lock).context("could not write the lock file")?;
        write_atomically(&path, text.as_bytes())
    }

    /// Edits the lock file structurally and writes it back in one step, leaving
    /// every field `edit` doesn't touch as it was: how safe mode keeps what it
    /// remembers beside what is installed. A missing file is an empty lock, and
    /// one `edit` leaves unchanged isn't written at all.
    pub fn edit_lock(&self, edit: impl FnOnce(&mut Value) -> Result<()>) -> Result<()> {
        let mut lock = self.lock_json()?;
        let before = lock.clone();
        edit(&mut lock)?;
        if lock == before {
            return Ok(());
        }
        let text = toml::to_string_pretty(&lock).context("could not write the lock file")?;
        write_atomically(&self.root.join(LOCK), text.as_bytes())
    }

    /// The lock file as a structured value, for safe mode's reads (`edit_lock` writes).
    pub fn lock_value(&self) -> Result<Value> {
        self.lock_json()
    }

    /// The icon a plugin's manifest names, read from the store: what the page
    /// draws beside it, and `None` when it declares none or the file is gone.
    pub fn icon(&self, entry: &LockEntry, manifest: &PluginManifest) -> Option<Vec<u8>> {
        let icon = manifest.icon.as_ref()?;
        let directory = self.store_dir(entry)?;
        let name = manifest.resolve(icon)?;
        fs::read(directory.join(name)).ok()
    }

    /// The assets a plugin's manifest names, as `assets.list` answers them:
    /// each one's kind and size, read from the store. One whose file is gone or
    /// no longer checks out is left out.
    pub fn asset_infos(
        &self,
        entry: &LockEntry,
        manifest: &PluginManifest,
    ) -> Vec<icebreak_plugin_api::assets::AssetInfo> {
        manifest
            .assets
            .keys()
            .filter_map(|name| {
                let (kind, bytes) = self.asset(entry, manifest, name).ok()?;
                Some(icebreak_plugin_api::assets::AssetInfo {
                    name: name.clone(),
                    kind,
                    bytes: bytes.len() as u64,
                })
            })
            .collect()
    }

    /// One asset's bytes, by the name the manifest gives it, checked again as
    /// it is read: the file on disk is what is shown or played.
    pub fn asset(
        &self,
        entry: &LockEntry,
        manifest: &PluginManifest,
        name: &str,
    ) -> Result<(icebreak_plugin_api::assets::AssetKind, Vec<u8>), String> {
        if !manifest.assets.contains_key(name) || !icebreak_plugin_api::assets::name_ok(name) {
            return Err(format!(
                "{} carries no asset named `{name}`: its manifest's `assets` names what it has",
                manifest.id
            ));
        }
        let directory = self
            .store_dir(entry)
            .ok_or_else(|| format!("{} isn't in the store", manifest.id))?;
        let path = directory.join(ASSETS).join(name);
        let length = fs::metadata(&path)
            .map_err(|_| format!("the asset `{name}` is missing from the store"))?
            .len();
        if length > icebreak_plugin_api::assets::MAX_ASSET_BYTES {
            return Err(format!("the asset `{name}` is past its cap"));
        }
        let bytes = fs::read(&path)
            .map_err(|error| format!("the asset `{name}` can't be read: {error}"))?;
        let kind = icebreak_plugin_api::assets::check(name, &bytes).map_err(|error| error.0)?;
        Ok((kind, bytes))
    }

    /// The manifest a lock entry names, read from the content-addressed store.
    pub fn manifest(&self, entry: &LockEntry) -> Result<PluginManifest> {
        let text = self.manifest_text(entry)?;
        PluginManifest::parse(&text).map_err(|error| anyhow::anyhow!("{error}"))
    }

    /// The manifest's own text, which the interface reads with
    /// [`crate::Manifest`]: `permissions`, `settings` and `tweaks` as
    /// the file wrote them, where that read keeps only what it draws.
    pub fn manifest_text(&self, entry: &LockEntry) -> Result<String> {
        let directory = self
            .store_dir(entry)
            .context("its files are missing from the plugin store")?;
        let path = directory.join(MANIFEST_FILE);
        fs::read_to_string(&path).with_context(|| format!("could not read {}", path.display()))
    }
}
