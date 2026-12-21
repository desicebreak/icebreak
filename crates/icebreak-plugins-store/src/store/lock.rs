use super::*;

pub(super) fn write_file(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut file =
        fs::File::create(path).with_context(|| format!("could not write {}", path.display()))?;
    file.write_all(bytes)
        .with_context(|| format!("could not write {}", path.display()))?;
    file.sync_all()
        .with_context(|| format!("could not flush {}", path.display()))
}

/// Flushes a directory's names, so the files it lists survive a power cut.
pub(super) fn sync_dir(path: &Path) -> Result<()> {
    #[cfg(windows)]
    let flushed = {
        use std::os::windows::fs::OpenOptionsExt;
        // Windows opens a directory only when `FILE_FLAG_BACKUP_SEMANTICS` says
        // it is deliberate, and flushing it wants a writable handle: a read-only
        // one is refused, flag or not. Both together are what `sync_all` on a
        // directory needs here.
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        fs::OpenOptions::new()
            .write(true)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(path)
            .and_then(|directory| directory.sync_all())
    };
    #[cfg(not(windows))]
    let flushed = fs::File::open(path).and_then(|directory| directory.sync_all());
    flushed.with_context(|| format!("could not flush {}", path.display()))
}

/// Removes a directory and what is in it, taking one that is already gone as
/// removed: what matters is that it isn't there afterwards.
pub(super) fn remove_all(directory: &Path) -> Result<()> {
    match fs::remove_dir_all(directory) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => {
            Err(error).with_context(|| format!("could not remove {}", directory.display()))
        }
    }
}

/// Every `store/` directory a lock file names, for a plugin's current version
/// and for the one it keeps to roll back to.
///
/// What the lock file says rather than what is on disk: it is what an install
/// has to leave, and what an uninstall has to remove.
pub(super) fn lock_dirs(root: &Path, lock: &Value) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    let entries = lock
        .get("plugins")
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(|plugins| plugins.values());
    for entry in entries {
        for named in [Some(entry), entry.get("previous")].into_iter().flatten() {
            for key in ["store", "module_sha256", "manifest_sha256"] {
                let sha = named.get(key).and_then(Value::as_str).unwrap_or("");
                if sha.is_empty() {
                    continue;
                }
                let directory = root.join(STORE).join(sha.to_ascii_lowercase());
                if !dirs.contains(&directory) {
                    dirs.push(directory);
                }
            }
        }
    }
    dirs
}

/// Replaces a file in one step: a reader either sees the old bytes or the new
/// ones, never half of both.
pub(super) fn write_atomically(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("could not create {}", parent.display()))?;
    }
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, bytes)
        .with_context(|| format!("could not write {}", temporary.display()))?;
    fs::rename(&temporary, path).with_context(|| format!("could not replace {}", path.display()))
}

/// The lock file's shape, as the installer writes it.
///
/// The installer owns the file; this side reads it. Both agree on a version so
/// that a later format is refused with both numbers rather than read as an
/// empty one — a lock file this build can't parse is not a lock file with
/// nothing installed, and treating it that way would forget every plugin.
pub const LOCK_VERSION: u32 = 1;

/// What is installed, from `lock.json`.
#[derive(Debug, Default, Deserialize)]
pub struct Lock {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub plugins: BTreeMap<PluginId, LockEntry>,
}

/// One installed plugin: where it came from, what was installed, and whether
/// the person turned it on.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct LockEntry {
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub path: String,
    #[serde(default, rename = "ref")]
    pub reference: String,
    /// The commit that was installed, which is the pin.
    #[serde(default)]
    pub rev: String,
    /// The store directory the installer wrote, named by the lock file rather
    /// than derived here: the address covers the module and the manifest
    /// together, so a side that has only one digest can't compute it.
    #[serde(default)]
    pub store: String,
    /// The SHA-256 of the module that runs.
    #[serde(default)]
    pub module_sha256: String,
    /// The SHA-256 of the manifest the module was reviewed with.
    #[serde(default)]
    pub manifest_sha256: String,
    /// One SHA-256 over the assets it carries, by name and content; empty for
    /// a plugin that carries none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub assets_sha256: String,
    /// Whether the person turned it on.
    #[serde(default)]
    pub enabled: bool,
    /// The version the install before this one wrote: what Roll back returns
    /// to, with the fields it had then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous: Option<Box<LockEntry>>,
}
