use super::*;

/// Reads every asset the manifest names, checks each and their total, and
/// writes them under `out` as `asset-<name>`, beside the module: a name is a
/// key of plain characters, so none can land anywhere else.
pub(super) fn assets(
    snapshot: &git::Snapshot,
    manifest: &PluginManifest,
    out: &Path,
) -> anyhow::Result<Vec<AssetFile>> {
    use icebreak_plugin_api::assets;
    let mut written = Vec::with_capacity(manifest.assets.len());
    let mut total = Vec::with_capacity(manifest.assets.len());
    for (name, named) in &manifest.assets {
        let shown = named.display().to_string();
        let relative = manifest.resolve(named).with_context(|| {
            format!(
                "`{MANIFEST_FILE}` names `{shown}` for the asset `{name}`, which isn't a path \
                 inside the plugin's folder"
            )
        })?;
        let bytes = snapshot.file(&relative, ASSET_CAP)?.with_context(|| {
            format!("`{MANIFEST_FILE}` names `{shown}` for the asset `{name}`, which isn't in the plugin")
        })?;
        assets::check(name, &bytes).map_err(|error| anyhow::anyhow!("{error}"))?;
        total.push(bytes.len() as u64);
        let path = write(out, Path::new(&format!("asset-{name}")), &bytes)?;
        written.push(AssetFile {
            name: name.clone(),
            path,
        });
    }
    assets::check_total(total).map_err(|error| anyhow::anyhow!("{error}"))?;
    Ok(written)
}

/// Writes one file where the parent can copy it from, at its path inside the
/// plugin, and returns the absolute path as text.
pub(super) fn write(out: &Path, relative: &Path, bytes: &[u8]) -> anyhow::Result<String> {
    let target = out.join(relative);
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("`{}` couldn't be made", parent.display()))?;
    }
    std::fs::write(&target, bytes)
        .with_context(|| format!("`{}` couldn't be written", target.display()))?;
    let path = target.to_str().with_context(|| {
        format!(
            "`{}` isn't a path the parent can read as text",
            target.display()
        )
    })?;
    Ok(path.to_owned())
}

/// The one URL `fetch` was given.
pub(super) fn url(arguments: Vec<String>) -> anyhow::Result<String> {
    let mut url = None;
    for argument in arguments {
        if argument.starts_with('-') {
            bail!("unknown argument `{argument}`; try `icebreak-plugins --help`");
        }
        if let Some(first) = &url {
            bail!("`fetch` takes one URL, not `{first}` and `{argument}`");
        }
        url = Some(argument);
    }
    url.context("`fetch` needs the URL of a plugin's repository")
}

/// Writes the one object the parent reads, on one line, and flushes it: the
/// process may exit before a buffer would have gone out.
pub(super) fn print(report: &Report) -> anyhow::Result<()> {
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    serde_json::to_writer(&mut out, report).context("the report isn't writable as JSON")?;
    writeln!(out).context("the report couldn't be written")?;
    out.flush().context("the report couldn't be written")
}

/// A directory of work that is removed when it goes out of scope.
///
/// `tempfile` isn't a dependency of this crate and the name only has to be
/// unique within one process, so the process id and a counter are enough.
#[derive(Debug)]
pub(super) struct Scratch {
    pub(super) path: PathBuf,
    /// Set once the directory is the parent's to delete, so it must be left
    /// alone here.
    pub(super) keep: bool,
}

impl Scratch {
    pub(super) fn new(prefix: &str) -> std::io::Result<Scratch> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let parent = std::env::temp_dir();
        for _ in 0..64 {
            let path = parent.join(format!(
                "{prefix}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match std::fs::create_dir(&path) {
                Ok(()) => {
                    return Ok(Scratch { path, keep: false });
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Err(std::io::Error::other(
            "a temporary directory couldn't be made",
        ))
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    /// Hands the directory over: the parent has been told where it is, and
    /// deletes it after copying what it holds.
    pub(super) fn keep(mut self) {
        self.keep = true;
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if !self.keep {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}
