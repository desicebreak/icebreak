use super::*;

impl Themes {
    /// The store in a data folder.
    pub fn open(data_dir: &Path) -> Self {
        Themes {
            root: data_dir.join("themes"),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Every theme the lock file names, by id.
    pub fn entries(&self) -> Result<BTreeMap<String, Entry>> {
        let lock = self.lock_json()?;
        let Some(themes) = lock.get("themes") else {
            return Ok(BTreeMap::new());
        };
        serde_json::from_value(themes.clone()).context("the lock file's themes aren't readable")
    }

    /// Every installed theme whose files are where the lock file says and
    /// whose `theme.toml` is the one installed. One that isn't is left out,
    /// with a warning; the rest still show.
    pub fn installed(&self) -> Vec<Installed> {
        self.installed_and_refused().0
    }

    /// The installed themes this Icebreak reads, and those it refuses with
    /// why, by id, so the window can say so instead of leaving one out
    /// without a word.
    pub fn installed_and_refused(&self) -> (Vec<Installed>, Vec<(String, String)>) {
        let (mut installed, mut refused) = (Vec::new(), Vec::new());
        let lock = match self.lock_json() {
            Ok(lock) => lock,
            Err(error) => {
                tracing::warn!(%error, "could not read the installed themes");
                refused.push((LOCK.to_owned(), format!("{error:#}")));
                return (installed, refused);
            }
        };
        // Read one by one, so one entry that's wrong is named and the rest
        // still show.
        let entries = lock
            .get("themes")
            .and_then(Value::as_object)
            .into_iter()
            .flatten();
        for (id, value) in entries {
            let entry = match Entry::deserialize(value) {
                Ok(entry) => entry,
                Err(error) => {
                    tracing::warn!(%id, %error, "an installed theme's entry isn't readable");
                    refused.push((
                        id.clone(),
                        format!("its lock file entry isn't readable: {error}"),
                    ));
                    continue;
                }
            };
            let id = id.clone();
            match self.load(&id, &entry) {
                Ok(theme) => installed.push(theme),
                Err(error) => {
                    tracing::warn!(%id, %error, "an installed theme was left out");
                    refused.push((id, format!("{error:#}")));
                }
            }
        }
        (installed, refused)
    }

    pub(super) fn load(&self, id: &str, entry: &Entry) -> Result<Installed> {
        if !is_address(&entry.store) {
            anyhow::bail!("its store directory isn't one Icebreak names");
        }
        let folder = self.root.join(STORE).join(&entry.store);
        let text = fs::read_to_string(folder.join(MANIFEST))
            .with_context(|| format!("{} is missing", folder.display()))?;
        if hex(&Sha256::digest(text.as_bytes())) != entry.manifest_sha256 {
            anyhow::bail!("its {MANIFEST} changed since it was installed");
        }
        let package = Package::parse(&text).map_err(|error| anyhow::anyhow!(error.0))?;
        if package.id != id {
            anyhow::bail!("its {MANIFEST} is for {}", package.id);
        }
        Ok(Installed {
            id: id.to_owned(),
            entry: entry.clone(),
            folder,
            package,
        })
    }

    /// Writes a fetched theme into `store/` and `lock.toml`: the version it
    /// replaces is kept to roll back to, the one before is removed.
    pub fn install(&self, fetched: &Fetched) -> Result<()> {
        let package = fetched.package();
        let id = package.id.as_str();
        let manifest_sha256 = hex(&Sha256::digest(fetched.files.manifest.as_bytes()));
        let address = digest(&fetched.files);
        let mut lock = self.lock_json()?;
        let installed = lock
            .get("themes")
            .and_then(|themes| themes.get(id))
            .cloned();
        if let Some(entry) = &installed {
            let source = entry.get("source").and_then(Value::as_str).unwrap_or("");
            let path = entry.get("path").and_then(Value::as_str).unwrap_or("");
            if source != fetched.source || path != fetched.path {
                anyhow::bail!("another theme already uses {id}");
            }
        }
        let mut entry = serde_json::json!({
            "source": fetched.source,
            "path": fetched.path,
            "ref": if fetched.reference.is_empty() { "HEAD" } else { fetched.reference.as_str() },
            "rev": fetched.rev,
            "origin": if fetched.listed {
                "marketplace"
            } else if check::github(&fetched.source) {
                "url"
            } else {
                "local"
            },
            "store": address,
            "manifest_sha256": manifest_sha256,
            "cost": fetched.report.cost.text(),
        });
        // The version replaced is kept to roll back to. The same files again
        // keep the version that one would roll back to, so a reinstall
        // neither loses roll back nor deletes its files.
        if let Some(mut previous) = installed {
            let previous =
                if previous.get("store").and_then(Value::as_str) == Some(address.as_str()) {
                    previous.get("previous").cloned()
                } else {
                    if let Some(object) = previous.as_object_mut() {
                        object.remove("previous");
                    }
                    Some(previous)
                };
            if let Some(previous) = previous {
                entry
                    .as_object_mut()
                    .expect("built as an object")
                    .insert("previous".into(), previous);
            }
        }
        let before = self.store_dirs(&lock);
        self.write_folder(&fetched.files, &address)?;
        let object = lock
            .as_object_mut()
            .context("the lock file isn't a table")?;
        object
            .entry("themes")
            .or_insert_with(|| Value::Object(Default::default()))
            .as_object_mut()
            .context("the lock file's themes aren't a table")?
            .insert(id.to_owned(), entry);
        self.write_lock(&lock)?;
        self.prune(&before, &lock);
        Ok(())
    }

    /// Goes back to the version the last install replaced.
    pub fn roll_back(&self, id: &str) -> Result<()> {
        let mut lock = self.lock_json()?;
        let before = self.store_dirs(&lock);
        let themes = lock
            .get_mut("themes")
            .and_then(Value::as_object_mut)
            .context("no theme is installed")?;
        let entry = themes.get_mut(id).context("that theme isn't installed")?;
        let previous = entry
            .get("previous")
            .cloned()
            .context("there's no earlier version to go back to")?;
        *entry = previous;
        self.write_lock(&lock)?;
        self.prune(&before, &lock);
        Ok(())
    }

    /// Removes a theme and its files.
    pub fn uninstall(&self, id: &str) -> Result<()> {
        let mut lock = self.lock_json()?;
        let before = self.store_dirs(&lock);
        if let Some(themes) = lock.get_mut("themes").and_then(Value::as_object_mut) {
            themes.remove(id);
        }
        self.write_lock(&lock)?;
        self.prune(&before, &lock);
        Ok(())
    }

    pub(super) fn lock_json(&self) -> Result<Value> {
        let path = self.root.join(LOCK);
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(serde_json::json!({ "version": LOCK_VERSION, "themes": {} }));
            }
            Err(error) => {
                return Err(error).with_context(|| format!("could not read {}", path.display()));
            }
        };
        let lock: Value = toml::from_str(&text)
            .with_context(|| format!("{} isn't a lock file", path.display()))?;
        let version = lock.get("version").and_then(Value::as_u64).unwrap_or(0);
        if version > LOCK_VERSION {
            anyhow::bail!(
                "{} is a version {version} lock file and this build reads version {LOCK_VERSION}",
                path.display()
            );
        }
        Ok(lock)
    }

    pub(super) fn write_lock(&self, lock: &Value) -> Result<()> {
        let toml_value = toml::Value::try_from(lock).context("could not encode the lock file")?;
        let mut text =
            toml::to_string_pretty(&toml_value).context("could not write the lock file")?;
        if !text.ends_with('\n') {
            text.push('\n');
        }
        write_atomically(&self.root.join(LOCK), text.as_bytes())
    }

    /// Every store directory the lock file's themes name.
    pub(super) fn store_dirs(&self, lock: &Value) -> Vec<PathBuf> {
        let mut dirs = Vec::new();
        let entries = lock
            .get("themes")
            .and_then(Value::as_object)
            .into_iter()
            .flat_map(|themes| themes.values());
        for entry in entries {
            for named in [Some(entry), entry.get("previous")].into_iter().flatten() {
                if let Some(store) = named.get("store").and_then(Value::as_str)
                    && is_address(store)
                {
                    let directory = self.root.join(STORE).join(store);
                    if !dirs.contains(&directory) {
                        dirs.push(directory);
                    }
                }
            }
        }
        dirs
    }

    pub(super) fn prune(&self, before: &[PathBuf], lock: &Value) {
        let after = self.store_dirs(lock);
        for directory in before.iter().filter(|directory| !after.contains(directory)) {
            if let Err(error) = fs::remove_dir_all(directory)
                && error.kind() != std::io::ErrorKind::NotFound
            {
                tracing::warn!(%error, "could not remove a theme version from the store");
            }
        }
    }

    /// Writes the files into `store/<address>/` through a temporary
    /// directory renamed into place, so a half-written theme is never named.
    pub(super) fn write_folder(&self, files: &Files, address: &str) -> Result<()> {
        let target = self.root.join(STORE).join(address);
        if holds(&target, files) {
            return Ok(());
        }
        let temporary = self.root.join(STORE).join(format!(".{address}.tmp"));
        let _ = fs::remove_dir_all(&temporary);
        fs::create_dir_all(&temporary)
            .with_context(|| format!("could not create {}", temporary.display()))?;
        write_file(&temporary.join(MANIFEST), files.manifest.as_bytes())?;
        for (relative, bytes) in &files.files {
            let path = temporary.join(relative);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)
                    .with_context(|| format!("could not create {}", parent.display()))?;
            }
            write_file(&path, bytes)?;
        }
        if let Some((licence, bytes)) = &files.licence {
            write_file(&temporary.join(licence), bytes)?;
        }
        let _ = fs::remove_dir_all(&target);
        fs::rename(&temporary, &target)
            .with_context(|| format!("could not move the theme into {}", target.display()))
    }
}

/// Whether `folder` already holds exactly these files, so an install of the
/// same version can keep it; an edited or cut-short copy is written again.
pub(super) fn holds(folder: &Path, files: &Files) -> bool {
    let same = |path: PathBuf, bytes: &[u8]| {
        fs::metadata(&path).is_ok_and(|meta| meta.len() == bytes.len() as u64)
            && fs::read(&path).is_ok_and(|read| read == bytes)
    };
    same(folder.join(MANIFEST), files.manifest.as_bytes())
        && files
            .files
            .iter()
            .all(|(relative, bytes)| same(folder.join(relative), bytes))
        && files
            .licence
            .as_ref()
            .is_none_or(|(licence, bytes)| same(folder.join(licence), bytes))
}

/// A theme's files named by one digest: `theme.toml`'s, then each file's path
/// and digest. Two versions that differ in one font have two; it names the
/// store directory a version is installed in, and is the `sha256` the
/// marketplace's catalog pins a listed theme to.
pub fn digest(files: &Files) -> String {
    let mut digest = Sha256::new();
    digest.update(b"theme.toml:");
    digest.update(hex(&Sha256::digest(files.manifest.as_bytes())).as_bytes());
    for (path, bytes) in &files.files {
        digest.update(b"\n");
        digest.update(theme_path(path).as_bytes());
        digest.update(b":");
        digest.update(hex(&Sha256::digest(bytes)).as_bytes());
    }
    hex(&digest.finalize())
}

/// A store directory's name: 64 lowercase hex digits, so a lock file can't
/// name a directory outside `store/`.
pub(super) fn is_address(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

pub(super) fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02x}");
        out
    })
}

pub(super) fn write_file(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut file =
        fs::File::create(path).with_context(|| format!("could not write {}", path.display()))?;
    file.write_all(bytes)
        .with_context(|| format!("could not write {}", path.display()))?;
    file.sync_all()
        .with_context(|| format!("could not flush {}", path.display()))
}

pub(super) fn write_atomically(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("could not create {}", parent.display()))?;
    }
    // Named for this process, so the app and `icebreak theme install` writing
    // at once don't write into one temporary file; flushed before the rename,
    // so a crash leaves the old lock file or the new one, never half of one.
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let number = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let name = path
        .file_name()
        .map_or_else(Default::default, |name| name.to_string_lossy().into_owned());
    let temporary = path.with_file_name(format!(".{name}.{}.{number}.tmp", std::process::id()));
    if let Err(error) = write_file(&temporary, bytes) {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    fs::rename(&temporary, path).with_context(|| {
        let _ = fs::remove_file(&temporary);
        format!("could not replace {}", path.display())
    })
}
