//! The marketplace: the registry repository, the entries it holds, and what
//! browsing it gives the page.
//!
//! The registry is a git repository and nothing else — no server, no API
//! (`docs/plugins/marketplace.md`):
//!
//! ```text
//! marketplace/
//!   plugins/com.example.word-filter.toml   an entry, one per plugin
//!   icons/com.example.word-filter.webp     128×128, at most 24 KiB
//!   index.toml                             what the repository lists
//! ```
//!
//! Browsing fetches that repository through the same machinery a URL install
//! uses — `icebreak-plugins catalog`, which runs for seconds in a process of its
//! own and prints what it read. Everything after the fetch happens here, on
//! plain JSON and bytes, so what a registry is allowed to contain is checked
//! where it can be tested without a repository ([`Catalog::read`]).
//!
//! **What a listing promises.** An entry pins one commit and the SHA-256 of the
//! module that commit holds, and names the public `source` a maintainer read
//! before merging it. The listing says *Reviewed* because a person read that
//! source and its permissions; [`Catalog::verify`] compares what an install
//! fetched against the entry, so a repository that changed under its pin is
//! refused rather than run.
//!
//! **Icons are the registry's.** A registry holds its own icons, so browsing
//! contacts one repository and no plugin author's image host, and no address is
//! leaked to them. The bytes are kept here, and the page asks for them by
//! [`icon_url`], which is what makes a picture decode only when its row is on
//! screen (see `application::plugin_page`). The catalog and decoded icons go
//! with the page. A recent repository snapshot can be reopened from disk.

mod cache;

use std::collections::BTreeMap;

use std::time::Duration;

pub use cache::{FRESH_FOR, load_cached};

use std::sync::Arc;

use icebreak_plugin_api::capability::HostPattern;

use icebreak_plugin_api::manifest::Version;

pub use icebreak_plugin_api::marketplace::{
    ENTRIES, ICON_BYTES, ICON_SIDE, ICONS, INDEX, osi_approved, webp_size,
};

use icebreak_plugin_api::marketplace::{id_of, inside, is_hex};

use icebreak_plugin_api::{API_VERSION, PluginId};

use serde::Deserialize;

use super::page::{Installed, Kind, Listing, Origin, Update};

use icebreak_plugins_store::installing::Fetched;

mod entry;

pub use entry::*;

/// The scheme a listing's icon is asked for under: `plugin-icon://<id>`.
pub const ICON_SCHEME: &str = "plugin-icon://";

/// The Icebreak organization's registry.
pub const REGISTRY: &str = "https://github.com/desicebreak/marketplace";

/// The variable that points browsing at another registry, which is how a
/// registry is tried before it is published and how the tests reach a
/// repository on this disk.
pub const REGISTRY_VARIABLE: &str = "ICEBREAK_PLUGIN_REGISTRY";

/// The registry browsing reads: the published one, or the one this build was
/// pointed at.
pub fn registry() -> String {
    std::env::var(REGISTRY_VARIABLE)
        .ok()
        .map(|named| named.trim().to_owned())
        .filter(|named| !named.is_empty())
        .unwrap_or_else(|| REGISTRY.to_owned())
}

/// The address the page asks for an entry's icon by.
pub fn icon_url(id: &str) -> String {
    format!("{ICON_SCHEME}{id}")
}

/// The entry id an icon's address names, or `None` for an address that isn't
/// one of ours.
pub fn icon_id(url: &str) -> Option<&str> {
    url.strip_prefix(ICON_SCHEME).filter(|id| !id.is_empty())
}

/// One plugin's entry, as `plugins/<id>.toml` holds it.
///
/// The fields the listing draws are the ones the plugin's own manifest
/// declares, copied here by the registry's CI so that browsing reads one
/// repository: the plugin's manifest is never fetched to draw a row.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    /// A plugin, or a theme. An entry that doesn't say is a plugin, which is
    /// every entry a registry wrote before themes were listed.
    pub kind: Kind,
    pub id: String,
    pub name: String,
    pub description: String,
    pub authors: Vec<String>,
    pub version: String,
    /// The repository the plugin is installed from.
    pub repo: String,
    /// The folder in it, empty when its manifest is at the root.
    pub path: String,
    /// The commit the entry pins: a full git object name.
    pub rev: String,
    /// The SHA-256 of the module at that commit, checked again at install; a
    /// theme's is of its `theme.toml`.
    pub sha256: String,
    pub category: String,
    pub tags: Vec<String>,
    /// Where a maintainer read the source being listed.
    pub source: String,
    pub license: String,
    /// The icon's path in the registry, `icons/<id>.webp`.
    pub icon: Option<String>,
    /// What this version changed, in a line: optional, and what an update's
    /// review and its row say; empty when the entry doesn't (the row then says
    /// only the two versions).
    pub changes: String,
    pub capabilities: Vec<String>,
    pub network: Vec<String>,
    /// The plugins it ports, as the registry lists them (`ported_from`):
    /// what bringing plugins over from another client matches by.
    pub ported_from: Vec<super::bring::Original>,
    /// How another client's settings for it become its own (`import`),
    /// when its port says.
    pub import: Option<Arc<super::bring::Spec>>,
}

/// The most of an entry's `changes` that is kept, in characters.
pub const CHANGES_AT_MOST: usize = 200;

impl Entry {
    /// The address that installs exactly this entry: the commit it pins, and
    /// the folder inside its repository.
    pub fn url(&self) -> String {
        let mut url = String::with_capacity(self.repo.len() + self.rev.len() + 16);
        url.push_str(&self.repo);
        let local = self.repo.starts_with("file://");
        url.push_str(if local { "#ref=" } else { "@" });
        url.push_str(&self.rev);
        if !self.path.is_empty() {
            url.push_str(if local { "&path=" } else { "#path=" });
            url.push_str(&self.path);
        }
        url
    }

    /// The row the marketplace tab draws. Its icon is asked for by
    /// [`icon_url`], so a picture is decoded only where it is shown.
    pub fn listing(&self, reviewed: bool) -> Listing {
        Listing {
            kind: self.kind,
            id: self.id.clone(),
            name: self.name.clone(),
            description: self.description.clone(),
            author: self.authors.join(", "),
            version: self.version.clone(),
            category: self.category.clone(),
            tags: self.tags.clone(),
            icon: self
                .icon
                .as_ref()
                .map(|_| icon_url(&self.id))
                .filter(|_| reviewed),
            reviewed,
            capabilities: self.capabilities.clone(),
            network: self.network.clone(),
            ported_from: self.ported_from.clone(),
            import: self.import.clone(),
        }
    }

    /// A named branch and a different subfolder remain independent of
    /// the marketplace, even when the repository and plugin id match.
    pub fn tracks(&self, installed: &Installed) -> bool {
        self.repo == installed.source
            && self.path == installed.path
            && (matches!(installed.reference.as_str(), "" | "HEAD")
                || installed.reference.eq_ignore_ascii_case(&installed.commit))
    }

    /// The manifest and assets may change independently of the module.
    /// Keep the installed pin until the whole package has been verified.
    pub fn update_over(&self, installed: &Installed) -> Option<Update> {
        if installed.commit.eq_ignore_ascii_case(&self.rev)
            || matches!((self.version.parse::<Version>(), installed.version.parse::<Version>()),
                        (Ok(listed), Ok(have)) if listed < have)
        {
            return None;
        }
        Some(Update {
            version: self.version.clone(),
            changes: self.changes.clone(),
            adds: self
                .capabilities
                .iter()
                .filter(|capability| !installed.capabilities.contains(capability))
                .cloned()
                .collect(),
        })
    }
}

/// A plugin the registry no longer lists. One taken down for a security reason
/// is a notice for whoever has it (`docs/plugins/marketplace.md`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Delisted {
    pub id: String,
    pub reason: String,
    /// It was taken down because running it can't be trusted, rather than
    /// because its author stopped maintaining it.
    pub security: bool,
}

/// Why an entry, or the index, isn't one Icebreak can list. Each says what is
/// wrong with it, because the person who can fix it is the one who wrote it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The file isn't a TOML table, and why.
    NotToml(String),
    /// It names an API version this Icebreak doesn't speak; `None` when it
    /// names none.
    Api(Option<u64>),
    /// Its `id` isn't the id its file name gives, or isn't a plugin id.
    Id(String),
    /// A field a listing can't be drawn without is missing.
    Missing(&'static str),
    /// A commit that isn't a full git object name.
    Rev(String),
    /// A hash that isn't a SHA-256.
    Sha256(String),
    /// No license, or one an OSI-approved list doesn't know.
    License(String),
    /// No `source` link, or one that doesn't name the repository listing
    /// fetched: review can't have read what nobody links to.
    Source(String),
    /// The repository the plugin comes from isn't one Icebreak may fetch.
    Repository(String),
    /// A folder inside the repository that isn't one.
    Path(String),
    /// A host a plugin may reach that isn't a host.
    Host(String),
    /// An icon that isn't the registry's own, or isn't the size one may be.
    Icon(String),
    /// One plugin listed twice.
    Duplicate(String),
    /// A `kind` that is neither `plugin` nor `theme`.
    Kind(String),
    /// A theme that asks for capabilities or hosts: it has no code to use them.
    ThemePermissions,
}

impl Refusal {
    pub fn text(&self) -> String {
        match self {
            Refusal::NotToml(why) => format!("it isn't TOML Icebreak reads: {why}"),
            Refusal::Api(Some(api)) => {
                format!("it is for plugin API {api}, and this Icebreak speaks API {API_VERSION}")
            }
            Refusal::Api(None) => "it doesn't name its plugin API".into(),
            Refusal::Id(written) => {
                format!("`{written}` isn't the id its file names, or isn't a plugin id")
            }
            Refusal::Missing(field) => format!("it has no `{field}`"),
            Refusal::Rev(written) => format!(
                "`{written}` isn't a commit: an entry pins the full 40-character commit, not a \
                 branch"
            ),
            Refusal::Sha256(written) => {
                format!("`{written}` isn't the SHA-256 of the module it pins")
            }
            Refusal::License(written) if written.is_empty() => {
                "it has no license, and a listed plugin needs an OSI-approved one".into()
            }
            Refusal::License(written) => {
                format!("`{written}` isn't an OSI-approved license, and a listed plugin needs one")
            }
            Refusal::Source(written) if written.is_empty() => {
                "it has no `source` link, and review reads the source at that link".into()
            }
            Refusal::Source(written) => format!(
                "its `source` link `{written}` isn't the repository it names in `repo`, so it \
                 isn't the code review read"
            ),
            Refusal::Repository(written) => format!(
                "`{written}` isn't a repository Icebreak may fetch: an https:// address, or a \
                 file:// one for development"
            ),
            Refusal::Path(written) => format!(
                "`{written}` isn't a folder inside the repository: it can't be absolute or climb \
                 out with `..`"
            ),
            Refusal::Host(written) => {
                format!("`{written}` isn't a host a plugin may reach; a bare `*` is refused")
            }
            Refusal::Icon(written) => format!(
                "its icon `{written}` isn't `icons/<id>.webp`, a 128 by 128 WebP of at most 24 \
                 KiB, in the registry itself"
            ),
            Refusal::Duplicate(written) => format!("`{written}` is listed twice"),
            Refusal::Kind(written) => format!(
                "`{written}` isn't a kind this Icebreak lists: an entry is a `plugin` or a `theme`"
            ),
            Refusal::ThemePermissions => {
                "it is a theme and asks for permissions, and a theme has no code to use them".into()
            }
        }
    }
}

/// The fields an entry file is read as, before they are checked.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Written {
    kind: Option<String>,
    api: Option<u64>,
    id: Option<String>,
    name: Option<String>,
    version: Option<String>,
    description: Option<String>,
    authors: Vec<String>,
    repo: Option<String>,
    path: Option<String>,
    rev: Option<String>,
    sha256: Option<String>,
    category: Option<String>,
    tags: Vec<String>,
    source: Option<String>,
    license: Option<String>,
    icon: Option<String>,
    changes: Option<String>,
    permissions: Permissions,
    ported_from: Vec<WrittenOriginal>,
    import: Option<serde_json::Value>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct WrittenOriginal {
    #[serde(rename = "mod")]
    family: String,
    name: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Permissions {
    capabilities: Vec<String>,
    network: Vec<String>,
}

#[cfg(test)]
mod tests;
