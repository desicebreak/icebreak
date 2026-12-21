use super::*;

impl Entry {
    /// Reads one entry file, `plugins/<id>.toml`, and checks everything a
    /// listing promises.
    pub fn parse(text: &str, file: &str) -> Result<Entry, Refusal> {
        let written: Written =
            toml::from_str(text).map_err(|error| Refusal::NotToml(error.to_string()))?;
        match written.api {
            Some(api) if api == u64::from(API_VERSION) => {}
            other => return Err(Refusal::Api(other)),
        }
        // No `kind` is a plugin: registries listed nothing else before themes.
        // A kind a later Icebreak adds is refused here rather than offered as
        // something this one can't install.
        let kind = match written.kind.as_deref() {
            None | Some("plugin") => Kind::Plugin,
            Some("theme") => Kind::Theme,
            Some(other) => return Err(Refusal::Kind(other.to_owned())),
        };
        let id = written
            .id
            .filter(|id| !id.is_empty())
            .ok_or(Refusal::Missing("id"))?;
        if PluginId::parse(&id).is_err() || id_of(file) != Some(id.as_str()) {
            return Err(Refusal::Id(format!("{id} in {file}")));
        }
        let name = non_empty(written.name).ok_or(Refusal::Missing("name"))?;
        let version = non_empty(written.version).ok_or(Refusal::Missing("version"))?;
        let repo = non_empty(written.repo).ok_or(Refusal::Missing("repo"))?;
        if !fetchable(&repo) {
            return Err(Refusal::Repository(repo));
        }
        let path = written.path.unwrap_or_default();
        if !path.is_empty() && !inside(&path) {
            return Err(Refusal::Path(path));
        }
        let rev = written.rev.unwrap_or_default();
        if !is_hex(&rev, 40) {
            return Err(Refusal::Rev(rev));
        }
        let sha256 = written.sha256.unwrap_or_default();
        if !is_hex(&sha256, 64) {
            return Err(Refusal::Sha256(sha256));
        }
        let license = written.license.unwrap_or_default();
        if !osi_approved(&license) {
            return Err(Refusal::License(license));
        }
        let source = written.source.unwrap_or_default();
        // A maintainer reviewed the code at `source`. If it isn't the
        // repository the plugin is installed from, review read something else.
        if !names(&source, &repo) {
            return Err(Refusal::Source(source));
        }
        for host in &written.permissions.network {
            if HostPattern::parse(host).is_err() {
                return Err(Refusal::Host(host.clone()));
            }
        }
        if kind == Kind::Theme
            && !(written.permissions.capabilities.is_empty()
                && written.permissions.network.is_empty())
        {
            return Err(Refusal::ThemePermissions);
        }
        let icon = written.icon.filter(|icon| !icon.is_empty());
        if let Some(icon) = &icon
            && icon != &format!("{ICONS}/{id}.webp")
        {
            return Err(Refusal::Icon(icon.clone()));
        }
        // A map this Icebreak can't read leaves the plugin listed: only
        // bringing its settings over is lost.
        let import =
            written
                .import
                .as_ref()
                .and_then(|json| match super::super::bring::Spec::parse(json) {
                    Ok(spec) => Some(Arc::new(spec)),
                    Err(error) => {
                        tracing::warn!(%id, %error, "a listing's import map can't be read");
                        None
                    }
                });
        Ok(Entry {
            kind,
            id,
            name,
            description: written.description.unwrap_or_default(),
            authors: written.authors,
            version,
            repo,
            path,
            rev: rev.to_ascii_lowercase(),
            sha256: sha256.to_ascii_lowercase(),
            category: written.category.unwrap_or_default(),
            tags: written.tags,
            source,
            license,
            icon,
            changes: changes_line(written.changes),
            capabilities: written.permissions.capabilities,
            network: written.permissions.network,
            ported_from: written
                .ported_from
                .into_iter()
                .filter(|original| !original.name.trim().is_empty())
                .map(|original| super::super::bring::Original {
                    family: super::super::bring::Family::of_mod(&original.family),
                    name: original.name,
                })
                .collect(),
            import,
        })
    }
}

/// An entry's `changes` as one line of at most [`CHANGES_AT_MOST`] characters:
/// its first line, trimmed, and cut with an ellipsis when longer.
pub(super) fn changes_line(text: Option<String>) -> String {
    let line = text
        .as_deref()
        .and_then(|text| text.lines().map(str::trim).find(|line| !line.is_empty()))
        .unwrap_or_default();
    if line.chars().count() <= CHANGES_AT_MOST {
        return line.to_owned();
    }
    let kept: String = line.chars().take(CHANGES_AT_MOST - 1).collect();
    format!("{}\u{2026}", kept.trim_end())
}

pub(super) fn non_empty(text: Option<String>) -> Option<String> {
    text.map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
}

/// Whether the address is one Icebreak may fetch: https over the network, or
/// this disk for development (`fetch::parse` says the same).
pub(super) fn fetchable(url: &str) -> bool {
    (url.starts_with("https://") && url.len() > "https://".len())
        || (url.starts_with("file://") && url.len() > "file://".len())
}

/// Whether `source`, a URL a plugin was installed from, is `repo` or a
/// commit, reference or folder inside it.
pub fn names(source: &str, repo: &str) -> bool {
    let source = source.trim();
    if !fetchable(source) {
        return false;
    }
    let rest = source.strip_prefix(repo).unwrap_or_default();
    source.starts_with(repo) && (rest.is_empty() || rest.starts_with('#') || rest.starts_with('@'))
}

/// What `index.json` holds: which plugin ids this registry lists, one entry
/// file each, and which it has taken down.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Index {
    pub plugins: Vec<String>,
    pub delisted: Vec<Delisted>,
}

#[derive(Deserialize)]
pub(super) struct WrittenIndex {
    pub(super) api: Option<u64>,
    pub(super) plugins: Vec<String>,
    #[serde(default)]
    pub(super) delisted: Vec<WrittenDelisted>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct WrittenDelisted {
    pub(super) id: Option<String>,
    pub(super) reason: Option<String>,
    pub(super) security: bool,
}

impl Index {
    /// Reads `index.toml`.
    pub fn parse(text: &str) -> Result<Index, Refusal> {
        let written: WrittenIndex =
            toml::from_str(text).map_err(|error| Refusal::NotToml(error.to_string()))?;
        match written.api {
            Some(api) if api == u64::from(API_VERSION) => {}
            other => return Err(Refusal::Api(other)),
        }
        let mut plugins: Vec<String> = Vec::with_capacity(written.plugins.len());
        for id in written.plugins {
            if PluginId::parse(&id).is_err() {
                return Err(Refusal::Id(id));
            }
            if plugins.contains(&id) {
                return Err(Refusal::Duplicate(id));
            }
            plugins.push(id);
        }
        let mut delisted: Vec<Delisted> = Vec::with_capacity(written.delisted.len());
        for entry in written.delisted {
            let id = entry.id.unwrap_or_default();
            if PluginId::parse(&id).is_err() {
                return Err(Refusal::Id(id));
            }
            if delisted.iter().any(|listed| listed.id == id) {
                return Err(Refusal::Duplicate(id));
            }
            delisted.push(Delisted {
                id,
                reason: entry.reason.unwrap_or_default(),
                security: entry.security,
            });
        }
        Ok(Index { plugins, delisted })
    }
}

/// A registry's listings, its entries, and the icons it holds.
///
/// It exists only while Settings → Plugins is open: [`Catalog`] is dropped when
/// the page closes, the icons' bytes with it.
#[derive(Clone, Debug, Default)]
pub struct Catalog {
    /// The repository this came from, as the page shows it.
    pub source: String,
    /// The commit it was read at.
    pub rev: String,
    /// The rows the marketplace tab draws, in the order the index lists them.
    pub listings: Arc<[Listing]>,
    /// What installing and updating read, one per listing.
    pub entries: Vec<Entry>,
    /// What the registry took down.
    pub delisted: Vec<Delisted>,
    /// Each listing's icon, by plugin id, as the registry holds it.
    pub(super) icons: BTreeMap<String, Arc<[u8]>>,
    /// Entries the registry lists that Icebreak refused, in its own words, for
    /// the log. They aren't shown: a listing is a promise, and a broken one
    /// keeps nothing.
    pub refused: Vec<String>,
    pub(super) age: Duration,
}

impl PartialEq for Catalog {
    /// Two catalogs are equal when they are the same read of the same
    /// registry: `Notice` compares what it carries, and nothing compares the
    /// bytes of two fetches.
    fn eq(&self, other: &Self) -> bool {
        self.source == other.source
            && self.rev == other.rev
            && self.listings.len() == other.listings.len()
    }
}

impl Catalog {
    /// Reads a registry's files, checking every entry and every icon.
    ///
    /// `entries` and `icons` are the files the fetch read, by their path in the
    /// registry, and the bytes of each. Nothing here touches the disk or the
    /// network.
    pub fn read(
        source: &str,
        rev: &str,
        index: &str,
        entries: &[(String, String)],
        icons: &[(String, Vec<u8>)],
    ) -> Result<Catalog, Refusal> {
        let index = Index::parse(index)?;
        let mut listings: Vec<Listing> = Vec::with_capacity(index.plugins.len());
        let mut kept: Vec<Entry> = Vec::with_capacity(index.plugins.len());
        let mut bytes: BTreeMap<String, Arc<[u8]>> = BTreeMap::new();
        let mut refused: Vec<String> = Vec::new();
        for id in &index.plugins {
            let file = format!("{ENTRIES}/{id}.toml");
            let Some((_, text)) = entries.iter().find(|(path, _)| path == &file) else {
                refused.push(format!("`{file}` is listed and isn't in the registry"));
                continue;
            };
            let entry = match Entry::parse(text, &file) {
                Ok(entry) => entry,
                Err(refusal) => {
                    refused.push(format!("`{file}` isn't listed: {}", refusal.text()));
                    continue;
                }
            };
            if let Some(named) = &entry.icon {
                let Some((_, icon)) = icons.iter().find(|(path, _)| path == named) else {
                    refused.push(format!("`{}` isn't in the registry", named));
                    continue;
                };
                if let Err(refusal) = check_icon(named, icon) {
                    refused.push(format!("`{file}` isn't listed: {}", refusal.text()));
                    continue;
                }
                bytes.insert(entry.id.clone(), Arc::from(icon.as_slice()));
            }
            // A listing is reviewed because a maintainer read its source before
            // merging the entry that pins it (`docs/plugins/marketplace.md`).
            listings.push(entry.listing(true));
            kept.push(entry);
        }
        Ok(Catalog {
            source: source.to_owned(),
            rev: rev.to_owned(),
            listings: Arc::from(listings),
            entries: kept,
            delisted: index.delisted,
            icons: bytes,
            refused,
            age: Duration::ZERO,
        })
    }

    /// How old a disk snapshot already was when it was opened.
    pub fn age(&self) -> Duration {
        self.age
    }

    /// What installing reads: the entry for `id`.
    pub fn entry(&self, id: &str) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    /// An entry's icon, for the page to draw: it asks for it by
    /// [`icon_url`], and a row off screen asks for nothing.
    pub fn icon(&self, url: &str) -> Option<Arc<[u8]>> {
        icon_id(url).and_then(|id| self.icons.get(id).cloned())
    }

    /// How many icons are held, which is what closing the page lets go of.
    pub fn icon_count(&self) -> usize {
        self.icons.len()
    }

    /// Checks what an install fetched against the entry that named it: the
    /// commit the registry pinned, and the hash of the module that runs. A
    /// repository that changed under its pin is refused, because the review
    /// read the other one.
    pub fn verify(&self, entry: &Entry, fetched: &Fetched) -> Result<(), String> {
        if !fetched.rev.eq_ignore_ascii_case(&entry.rev) {
            return Err(format!(
                "{} is pinned to commit {} in the registry, and its repository gave {}; nothing \
                 was installed",
                entry.name,
                // `get`, not a slice: the helper's answer is text it wrote,
                // and a byte index into it can land inside a character.
                entry.rev.get(..8).unwrap_or(&entry.rev),
                fetched.rev.get(..8).unwrap_or(&fetched.rev),
            ));
        }
        let module = fetched.module.as_deref().unwrap_or_default();
        let actual = icebreak_plugins_store::store::sha256(module);
        if !actual.eq_ignore_ascii_case(&entry.sha256) {
            return Err(format!(
                "the module the registry lists for {} isn't the one its repository holds ({} \
                 instead of {}); nothing was installed",
                entry.name,
                &actual[..8.min(actual.len())],
                &entry.sha256[..8.min(entry.sha256.len())],
            ));
        }
        Ok(())
    }

    /// Says of each installed plugin whether the marketplace lists it, which
    /// is what makes its origin The marketplace rather than a git URL, and
    /// whether the registry lists a newer commit.
    pub fn describe(&self, installed: &mut [Installed]) {
        for plugin in installed.iter_mut() {
            let Some(entry) = self.entry(&plugin.id) else {
                continue;
            };
            // The pin is what an install wrote, so a plugin that came from this
            // registry is one whose source and folder the entry names.
            if entry.tracks(plugin) {
                plugin.origin = Origin::Marketplace;
                plugin.update = entry.update_over(plugin);
            }
        }
    }

    /// What a person with one of these plugins has to hear about: an entry
    /// taken down because running it can't be trusted.
    pub fn warnings(&self, installed: &[Installed]) -> Vec<String> {
        let mut warnings = Vec::new();
        for delisted in &self.delisted {
            if !delisted.security {
                continue;
            }
            let Some(plugin) = installed.iter().find(|plugin| plugin.id == delisted.id) else {
                continue;
            };
            let reason = if delisted.reason.is_empty() {
                String::new()
            } else {
                format!(": {}", delisted.reason)
            };
            warnings.push(format!(
                "{} was taken down from the marketplace for a security reason{reason}. Remove it \
                 in Settings → Plugins unless you trust this version.",
                plugin.name,
            ));
        }
        warnings
    }
}

/// Checks an icon the registry holds: 128 by 128, a WebP, at most 24 KiB.
pub(super) fn check_icon(path: &str, bytes: &[u8]) -> Result<(), Refusal> {
    if bytes.len() > ICON_BYTES {
        return Err(Refusal::Icon(path.to_owned()));
    }
    match webp_size(bytes) {
        Some((ICON_SIDE, ICON_SIDE)) => Ok(()),
        _ => Err(Refusal::Icon(path.to_owned())),
    }
}

/// What the helper prints for `icebreak-plugins catalog`, one JSON object tagged
/// by `kind`; see `icebreak-plugin-host`'s `fetch` module for the other side.
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub(super) enum Report {
    Catalog {
        source: String,
        rev: String,
        index: String,
        entries: Vec<FileText>,
        icons: Vec<FileIcon>,
        /// The directory the icons were written to, which is this side's to
        /// delete once they are read.
        scratch: Option<String>,
    },
    Error {
        error: String,
    },
}

#[derive(Deserialize)]
pub(super) struct FileText {
    pub(super) path: String,
    pub(super) text: String,
}

#[derive(Deserialize)]
pub(super) struct FileIcon {
    pub(super) path: String,
    pub(super) file: String,
    #[serde(default)]
    #[serde(rename = "bytes")]
    pub(super) _bytes: u64,
}

/// Fetches a registry and reads it: the helper does the git work, in a process
/// that ends with it, and everything after that is JSON and bytes.
pub(super) fn fetch(url: &str) -> Result<cache::Snapshot, String> {
    let program = icebreak_plugins_spawn::program().map_err(|error| format!("{error:#}"))?;
    let output = icebreak_plugins_spawn::command(&program)
        .arg("catalog")
        .arg(url)
        .output()
        .map_err(|error| format!("could not start {}: {error}", program.display()))?;
    let printed = String::from_utf8_lossy(&output.stdout);
    let report: Report = serde_json::from_str(&printed).map_err(|_| {
        if output.status.success() {
            "the plugin helper printed something that isn't a catalog report".to_owned()
        } else {
            "the plugin helper couldn't read the marketplace".to_owned()
        }
    })?;
    let (source, rev, index, entries, icons, scratch) = match report {
        Report::Catalog {
            source,
            rev,
            index,
            entries,
            icons,
            scratch,
        } => (source, rev, index, entries, icons, scratch),
        Report::Error { error } => return Err(error),
    };
    // The icons' bytes are read here and nowhere else: the files were written
    // for this side, and the directory goes with them. An icon over the cap is
    // read too, so that the entry it belongs to is the one refused.
    let mut read: Vec<(String, Vec<u8>)> = Vec::with_capacity(icons.len());
    for icon in &icons {
        let bytes = std::fs::read(&icon.file)
            .map_err(|error| format!("could not read {}: {error}", icon.file))?;
        read.push((icon.path.clone(), bytes));
    }
    if let Some(directory) = scratch {
        let _ = std::fs::remove_dir_all(directory);
    }
    let entries: Vec<(String, String)> = entries
        .into_iter()
        .map(|file| (file.path, file.text))
        .collect();
    Ok(cache::Snapshot {
        source,
        rev,
        index,
        entries,
        icons: read,
    })
}
