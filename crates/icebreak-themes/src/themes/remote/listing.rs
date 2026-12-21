use super::*;

/// One theme the catalog lists, pinned to a commit and its files' digest.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Listing {
    /// The `id` in its `theme.toml`, which an install checks.
    pub id: String,
    pub name: String,
    pub author: String,
    /// Its repository, `https://github.com/<owner>/<repository>`.
    pub repo: String,
    /// The folder `theme.toml` is in; empty for the repository's root.
    #[serde(default)]
    pub path: String,
    /// The commit it's listed at.
    pub commit: String,
    /// [`super::install::digest`] of its files at that commit.
    pub sha256: String,
    #[serde(default)]
    pub description: String,
    /// A picture of it, on `raw.githubusercontent.com`; empty for none.
    #[serde(default)]
    pub preview: String,
    /// Whether it has a light variant and a dark one.
    #[serde(default)]
    pub light: bool,
    #[serde(default)]
    pub dark: bool,
}

impl Listing {
    /// Where to fetch it from.
    pub fn repository(&self) -> Repository {
        Repository::parse(&self.repo)
            .map(|mut repository| {
                repository.reference = Some(self.commit.clone());
                repository.path.clone_from(&self.path);
                repository
            })
            .expect("a listing's repository was checked when the catalog was read")
    }

    /// "Dark", "Light" or "Dark and light".
    pub fn modes(&self) -> &'static str {
        match (self.dark, self.light) {
            (true, true) => "Dark and light",
            (false, true) => "Light",
            _ => "Dark",
        }
    }

    pub(super) fn problem(&self) -> Option<&'static str> {
        let repository = Repository::parse(&self.repo).ok();
        let plain = |text: &str, most: usize| {
            text.chars().count() <= most && !text.chars().any(super::super::refused_char)
        };
        if self.id.is_empty() || self.name.trim().is_empty() {
            Some("it has no id or name")
        } else if !plain(&self.name, 48) {
            Some("its name is too long or holds a control or text-direction character")
        } else if !plain(&self.author, super::super::package::MAX_AUTHOR) {
            Some("its author is too long or holds a control or text-direction character")
        } else if !plain(&self.description, super::super::package::MAX_DESCRIPTION) {
            Some("its description is too long or holds a control or text-direction character")
        } else if !repository.is_some_and(|repository| repository.reference.is_none()) {
            Some("its repo isn't a GitHub repository's address")
        } else if !self
            .path
            .split('/')
            .filter(|part| !part.is_empty())
            .all(folder_part)
        {
            Some("its path isn't a folder in the repository")
        } else if !is_commit(&self.commit) {
            Some("its commit isn't a full commit hash")
        } else if !is_digest(&self.sha256) {
            Some("its sha256 isn't a SHA-256 digest")
        } else if !self.preview.is_empty()
            && !self
                .preview
                .starts_with("https://raw.githubusercontent.com/")
        {
            Some("its preview isn't on raw.githubusercontent.com")
        } else {
            None
        }
    }
}

#[derive(Deserialize)]
pub(super) struct CatalogFile {
    pub(super) version: u64,
    #[serde(default)]
    pub(super) themes: Vec<toml::Value>,
}

/// Reads the catalog. One that isn't TOML, or is a version this Icebreak
/// doesn't read, is refused; an entry that's wrong is left out and named in
/// [`Catalog::skipped`], and the rest still list. A second entry with an id
/// already listed is left out too.
pub fn read_catalog(bytes: &[u8]) -> Result<Catalog, String> {
    if bytes.len() as u64 > MAX_CATALOG_BYTES {
        return Err("The theme catalog is too large to read".into());
    }
    let text = std::str::from_utf8(bytes)
        .map_err(|error| format!("The theme catalog couldn't be read: {error}"))?;
    let file: CatalogFile = toml::from_str(text)
        .map_err(|error| format!("The theme catalog couldn't be read: {error}"))?;
    if file.version == 0 || file.version > CATALOG_VERSION {
        return Err(format!(
            "The theme catalog is version {}, and this Icebreak reads version {CATALOG_VERSION}; an update may read it",
            file.version
        ));
    }
    let mut catalog = Catalog::default();
    for (index, value) in file.themes.into_iter().enumerate() {
        let listing = match value.try_into::<Listing>() {
            Ok(listing) => listing,
            Err(error) => {
                catalog
                    .skipped
                    .push(format!("entry {} isn't a listing: {error}", index + 1));
                continue;
            }
        };
        if let Some(problem) = listing.problem() {
            catalog
                .skipped
                .push(format!("{} was left out: {problem}", listing.id));
        } else if catalog.themes.iter().any(|listed| listed.id == listing.id) {
            catalog
                .skipped
                .push(format!("{} was left out: it's listed twice", listing.id));
        } else {
            catalog.themes.push(listing);
        }
    }
    Ok(catalog)
}
