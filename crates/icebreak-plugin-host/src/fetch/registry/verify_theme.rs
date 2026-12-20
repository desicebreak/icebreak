use super::*;

/// A theme's half: the hash of its `theme.json` at the pinned commit, and the
/// id it declares. What a theme may contain is the themes code's to check, as
/// an install of it does; a listing promises the file review read.
pub(super) fn verify_theme(entry: &Entry, snapshot: &Snapshot) -> anyhow::Result<String> {
    let text = snapshot
        .file(Path::new(THEME_FILE), MANIFEST_CAP)?
        .with_context(|| format!("`{}` holds no `{THEME_FILE}` at this commit", entry.repo))?;
    let sha256 = hex(Sha256::digest(&text).as_slice());
    if !sha256.eq_ignore_ascii_case(&entry.sha256) {
        bail!(
            "the entry pins `{}` and the `{THEME_FILE}` at that commit is `{sha256}`",
            entry.sha256
        );
    }
    #[derive(Deserialize)]
    struct Declared {
        id: String,
    }
    let text = std::str::from_utf8(&text)
        .map_err(|_| anyhow::anyhow!("`{THEME_FILE}` isn't UTF-8 text"))?;
    let declared: Declared =
        toml::from_str(text).with_context(|| format!("its `{THEME_FILE}` doesn't name its id"))?;
    if declared.id != entry.id {
        bail!(
            "the entry is for `{}`, and the theme declares `{}`",
            entry.id,
            declared.id
        );
    }
    Ok(sha256)
}

/// A plugin's half: its manifest, the module it names, and what the row copies
/// from the manifest.
pub(super) fn verify_plugin(entry: &Entry, snapshot: &Snapshot) -> anyhow::Result<String> {
    let manifest_text = snapshot
        .file(Path::new(MANIFEST_FILE), MANIFEST_CAP)?
        .with_context(|| format!("`{}` holds no `{MANIFEST_FILE}` at this commit", entry.repo))?;
    let manifest_text = String::from_utf8(manifest_text)
        .map_err(|_| anyhow::anyhow!("`{MANIFEST_FILE}` isn't UTF-8 text"))?;
    // Parsing the manifest is what checks its schema, its limits and its
    // permission hosts: a bare `*` never gets past `HostPattern::parse`.
    let manifest = PluginManifest::parse(&manifest_text)
        .map_err(|error| anyhow::anyhow!("its `{MANIFEST_FILE}` can't be used: {error}"))?;
    if manifest.id != PluginId::parse(&entry.id)? {
        bail!(
            "the entry is for `{}`, and the manifest declares `{}`",
            entry.id,
            manifest.id
        );
    }
    // Browsing draws the row from the entry, so the two have to agree about
    // what the plugin is and what it reaches.
    if manifest.name != entry.name || manifest.version.to_string() != entry.version {
        bail!(
            "the entry says `{}` {} and the manifest says `{}` {}",
            entry.name,
            entry.version,
            manifest.name,
            manifest.version
        );
    }
    let capabilities: Vec<String> = manifest
        .permissions
        .capabilities
        .iter()
        .map(ToString::to_string)
        .collect();
    if capabilities != entry.permissions.capabilities {
        bail!("the entry's capabilities aren't the manifest's");
    }
    let network: Vec<String> = manifest
        .permissions
        .network
        .iter()
        .map(ToString::to_string)
        .collect();
    if network != entry.permissions.network {
        bail!("the entry's hosts aren't the manifest's");
    }
    if manifest.license.as_deref() != Some(entry.license.as_str()) {
        bail!(
            "the entry's license is `{}` and the manifest's is `{}`",
            entry.license,
            manifest.license.as_deref().unwrap_or("none")
        );
    }
    // The row also shows what the manifest says about itself, so the copied
    // words are checked as those the plugin would show.
    if manifest.description.as_deref().unwrap_or_default() != entry.description {
        bail!("the entry's description isn't the manifest's");
    }
    if manifest.authors != entry.authors {
        bail!("the entry's authors aren't the manifest's");
    }

    // The module the entry pins, hashed as the parent hashes what it installs.
    let Some(named) = &manifest.entry else {
        bail!("a listed plugin has a module, and this manifest names none");
    };
    let relative = manifest.resolve(named).with_context(|| {
        format!(
            "the manifest names `{}`, which isn't in the plugin",
            named.display()
        )
    })?;
    let module = snapshot
        .file(&relative, super::super::MODULE_CAP)?
        .with_context(|| {
            format!(
                "the manifest names `{}`, which isn't in the plugin",
                named.display()
            )
        })?;
    let sha256 = hex(Sha256::digest(&module).as_slice());
    if !sha256.eq_ignore_ascii_case(&entry.sha256) {
        bail!(
            "the entry pins `{}` and the module at that commit is `{sha256}`",
            entry.sha256
        );
    }
    // The module syntax is checked the same way an install checks it.
    super::super::module::check(&module, &named.display().to_string())?;
    Ok(sha256)
}

/// The entry's icon, which every kind may have.
pub(super) fn verify_icon(entry: &Entry, file: &Path) -> anyhow::Result<()> {
    if let Some(icon) = &entry.icon {
        // The icon is the registry's own file, beside the entry's folder: CI
        // runs this inside a checkout of the registry, and a missing picture
        // is a row with no face.
        let root = file
            .parent()
            .and_then(Path::parent)
            .unwrap_or_else(|| Path::new("."));
        let picture = root.join(icon);
        let bytes = std::fs::read(&picture)
            .with_context(|| format!("`{icon}` is the entry's icon and isn't in the registry"))?;
        if bytes.len() > ICON_BYTES {
            bail!(
                "`{icon}` is {} bytes, and a registry's icons are at most {ICON_BYTES}",
                bytes.len()
            );
        }
        match webp_size(&bytes) {
            Some((ICON_SIDE, ICON_SIDE)) => {}
            other => bail!(
                "`{icon}` is {other:?} and a registry's icons are {ICON_SIDE} by {ICON_SIDE} WebP \
                 pictures"
            ),
        }
    }
    Ok(())
}

/// `verify-entry`, and the one JSON object it prints.
pub fn run_verify(arguments: Vec<String>) -> i32 {
    let mut file: Option<PathBuf> = None;
    for argument in arguments {
        if argument.starts_with('-') {
            eprintln!("icebreak-plugins: unknown argument `{argument}`");
            return 1;
        }
        if let Some(first) = &file {
            eprintln!(
                "icebreak-plugins: `verify-entry` takes one file, not `{}` and `{argument}`",
                first.display()
            );
            return 1;
        }
        file = Some(PathBuf::from(argument));
    }
    let Some(file) = file else {
        println!(
            "{}",
            json!({"kind": "error", "error": "`verify-entry` needs the path of an entry file"})
        );
        return 1;
    };
    match verify_entry(&file) {
        Ok(verified) => {
            println!(
                "{}",
                json!({
                    "kind": "verified",
                    "id": verified.id,
                    "rev": verified.rev,
                    "sha256": verified.sha256,
                })
            );
            0
        }
        Err(error) => {
            println!(
                "{}",
                json!({"kind": "error", "error": format!("{error:#}")})
            );
            1
        }
    }
}

/// `catalog`: reads a registry for the app to browse.
pub fn run_catalog(arguments: Vec<String>) -> i32 {
    let mut url: Option<String> = None;
    for argument in arguments {
        if argument.starts_with('-') {
            eprintln!("icebreak-plugins: unknown argument `{argument}`");
            return 1;
        }
        if let Some(first) = &url {
            eprintln!("icebreak-plugins: `catalog` takes one URL, not `{first}` and `{argument}`");
            return 1;
        }
        url = Some(argument);
    }
    let Some(url) = url else {
        println!(
            "{}",
            json!({"kind": "error", "error": "`catalog` needs the address of a registry"})
        );
        return 1;
    };
    match read_catalog(&url) {
        Ok(fetched) => {
            if let Err(error) = super::super::print(&fetched.report) {
                eprintln!("icebreak-plugins: the report couldn't be written: {error}");
                return 1;
            }
            fetched.keep();
            0
        }
        Err(error) => {
            println!(
                "{}",
                json!({"kind": "error", "error": format!("{error:#}")})
            );
            1
        }
    }
}

/// Fetches a registry and reads it, writing its icons where the parent copies
/// them from.
pub(super) fn read_catalog(url: &str) -> anyhow::Result<Fetched> {
    let source = super::super::url::Source::parse(url)?;
    if source.path.is_some() {
        bail!("a registry is a repository, not a folder in one: paste its own address");
    }
    let work = Scratch::new(".icebreak-fetch")?;
    let snapshot = Snapshot::open(&source, work.path())?;
    let handoff = Scratch::new(".icebreak-plugin")?;
    let catalog = catalog(&snapshot, &handoff)?;
    Ok(Fetched {
        report: Report::Catalog {
            source: source.repo,
            rev: snapshot.commit,
            index: catalog.index,
            entries: catalog
                .entries
                .into_iter()
                .map(|(path, text)| super::super::EntryFile { path, text })
                .collect(),
            icons: catalog
                .icons
                .into_iter()
                .map(|(path, file, bytes)| super::super::IconFile { path, file, bytes })
                .collect(),
            scratch: handoff.path().to_str().map(str::to_owned),
        },
        handoff: Some(handoff),
    })
}

/// Whether an entry's `repo` is an address a fetch may read.
///
/// A listing is written by a stranger and installed by someone who never reads
/// it, so it may name a repository over the network and nowhere else. A pasted
/// URL may still be `file://`, for local development and for the tests, but an
/// entry may not: reading a repository on this disk runs `git upload-pack`
/// against it, and a repository whose own config sets
/// `uploadpack.packObjectsHook` turns that into a command of its choosing — the
/// one thing a fetch promises a repository never gets to do.
pub(super) fn fetchable(url: &str) -> bool {
    url.starts_with("https://") && url.len() > "https://".len()
}

pub(super) fn names(source: &str, repo: &str) -> bool {
    let rest = source.strip_prefix(repo);
    match rest {
        Some(rest) => rest.is_empty() || rest.starts_with('#') || rest.starts_with('@'),
        None => false,
    }
}

pub(super) fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(char::from_digit(u32::from(byte >> 4), 16).unwrap_or('0'));
        out.push(char::from_digit(u32::from(byte & 0xf), 16).unwrap_or('0'));
    }
    out
}
