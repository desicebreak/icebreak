//! What Settings → Plugins shows, and what it asks for: the seam between the
//! page and the plugin runtime.
//!
//! The runtime keeps a [`View`] current and answers each [`Request`], through
//! [`Source`]. The page reads the view only while it's open, and builds its
//! rows from it then, so a closed page holds nothing. Until the runtime
//! exists, [`Fixture`] stands in for it in `--preview` and in tests, and
//! [`Unavailable`] everywhere else.

use std::fmt::Write as _;

use std::{path::PathBuf, sync::Arc};

use super::settings::{Edit, Form};

use icebreak_plugin_api::capability::Capability;

mod bulk;
mod fixture;
mod fixture_2;
mod installed;

pub use bulk::*;
pub use installed::*;

/// The default memory cap of one plugin instance, in 64 KiB WebAssembly
/// pages: 16 MiB.
pub const DEFAULT_PAGES: u32 = 256;

/// Everything the page shows.
#[derive(Clone, Debug, Default)]
pub struct View {
    pub helper: Helper,
    /// The installed plugins, in the order they're listed.
    pub installed: Vec<Installed>,
    pub catalog: Catalog,
    /// Installing from a git URL, or the review of a marketplace entry that
    /// is open.
    pub find: Find,
    /// Where each marketplace install or update stands, by plugin id: they
    /// run side by side, and a row says its own.
    pub progress: std::collections::BTreeMap<String, Progress>,
    /// The installs a selection asked for in one go, and how each ended.
    pub bulk: Option<Bulk>,
    pub advanced: Advanced,
    /// The plugins that were on when "Turn all plugins off" was pressed, by
    /// id, which "Turn them back on" restores; empty when nothing is
    /// remembered.
    pub all_off: Vec<String>,
    /// Bringing plugins over from another client: what was read, only once
    /// the person asked, and how the bringing went.
    pub bring: BringView,
}

/// Bringing plugins over from another client, as the page shows it. Nothing
/// here exists until the person asks: no folder is looked in on its own.
#[derive(Clone, Debug, Default)]
pub struct BringView {
    /// The clients found when the person asked to look, or the one in the
    /// folder they chose; `None` until then.
    pub found: Option<Arc<[crate::bring::Found]>>,
    /// Why the folder they chose gave nothing.
    pub problem: Option<String>,
    pub run: BringRun,
}

/// Bringing the plugins the person ticked.
#[derive(Clone, Debug, Default)]
pub enum BringRun {
    #[default]
    Idle,
    /// `done` of `total`, `name` being the one under way.
    Working {
        done: usize,
        total: usize,
        name: String,
    },
    /// What came over and what didn't, one line each.
    Done(Arc<[Brought]>),
}

/// One plugin to bring: the port to install and turn on, and the settings its
/// import map made of theirs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BringItem {
    /// The marketplace entry.
    pub id: String,
    pub name: String,
    /// What the other client called it.
    pub theirs: String,
    /// Our settings, by key, still to be checked by each setting's rules.
    pub settings: std::collections::BTreeMap<String, serde_json::Value>,
    /// Their settings no map names, and those a map couldn't read.
    pub unknown: Vec<String>,
}

/// How one plugin came over.
#[derive(Clone, Debug, PartialEq)]
pub struct Brought {
    pub id: String,
    pub name: String,
    pub theirs: String,
    /// Installed (or already there) and on; or why not.
    pub result: Result<(), String>,
    /// It was installed already, so only switched on.
    pub already: bool,
    /// Our settings set from theirs.
    pub applied: Vec<String>,
    /// Ours a value of theirs was given for that the setting refused, and why.
    pub refused: Vec<(String, String)>,
    /// Their settings that didn't come over.
    pub unknown: Vec<String>,
}

impl View {
    pub fn plugin(&self, id: &str) -> Option<&Installed> {
        self.installed.iter().find(|plugin| plugin.id == id)
    }
}

/// The `icebreak-plugins` helper process, which runs while any plugin
/// instance lives.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Helper {
    /// No instance lives, so no process does.
    #[default]
    Stopped,
    /// Its memory in bytes, sampled only while the page is open, where this
    /// system reports it.
    Running { memory: Option<u64> },
    /// The helper binary isn't beside Icebreak's. Everything else works.
    Missing,
    /// It crashed three times in a minute, so plugins stay off until
    /// Icebreak starts again.
    Crashed,
}

/// An installed plugin.
#[derive(Clone, Debug, Default)]
pub struct Installed {
    /// Stable network IDs declared by the manifest. None supports any network.
    pub networks: Option<Vec<String>>,
    /// Reverse-DNS, stable forever, as `com.example.word-filter`.
    pub id: String,
    pub name: String,
    pub description: String,
    pub authors: Vec<String>,
    pub version: String,
    /// The icon's own bytes, when its manifest named one and the install kept
    /// it. The page draws its initial instead when this is `None`, so a plugin
    /// without one still has a face in a list that expects one.
    ///
    /// Shared with the page's cache of what it read from disk, so a redraw
    /// copies a pointer rather than the picture.
    pub icon: Option<Arc<[u8]>>,
    pub enabled: bool,
    pub status: Status,
    /// A newer version on its ref; see [`Update`].
    pub update: Option<Update>,
    /// The version kept in `store/` to roll back to.
    pub previous: Option<String>,
    pub origin: Origin,
    pub source: String,
    /// The folder in that repository, empty when its manifest is at the root.
    pub path: String,
    /// The full commit it's pinned to.
    pub commit: String,
    /// The git ref the person chose, or HEAD for the default branch.
    pub reference: String,
    /// Whether the user consented to blocking sends when the plugin fails.
    pub blocks: bool,
    pub license: String,
    /// Capabilities its manifest declares and the user accepted, as
    /// `messages.read`.
    pub capabilities: Vec<String>,
    /// Hosts it may connect to: those its manifest declares, and those the
    /// user answered in the popup.
    pub grants: Vec<Grant>,
    /// Its memory cap, in 64 KiB pages.
    pub memory_pages: u32,
    /// How many of its requests for undeclared hosts were denied without
    /// asking, after three denials this session.
    pub quiet_denials: u32,
    /// Its own settings, from its manifest's `settings`: the form its page
    /// draws, with the values chosen.
    pub settings: Form,
    /// Why its manifest's settings couldn't be used, in the checker's words,
    /// when they couldn't: the page says so where they'd be.
    pub settings_refused: Option<String>,
    /// Its recent log lines, oldest first.
    pub log: Vec<LogLine>,
    /// What its code costs: processor time and calls in the last ten
    /// seconds and since Icebreak started, and its memory.
    pub usage: Usage,
    /// Where it runs: everywhere, unless the person turned it off in some
    /// servers or DMs, or chose the few it runs in.
    pub scope: icebreak_plugins_store::scopes::Scope,
    /// Its Discord routes that came close to Discord's limits, reached them
    /// or went over this session, the worst first, and how many requests it
    /// made on Discord in all.
    pub rates: Vec<icebreak_plugins_store::rates::Shown>,
    pub discord_requests: u64,
}

/// What one plugin's code costs, as its row and page show it.
pub use icebreak_plugins_store::usage::Shown as Usage;

/// What a plugin is doing; see the states in `docs/plugins/interface.md`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Status {
    /// Installed, not enabled.
    #[default]
    Off,
    /// Enabled, with no instance: it starts when something it waits for
    /// happens.
    Idle,
    Running,
    /// Being replaced by a new version, or reloaded from its folder.
    Updating,
    /// It failed once, and stays on: the runtime tries it again on its next
    /// trigger. A load that timed out on a busy machine lands here, which is not
    /// the same as being suspended and is what a person retries by using it.
    Faulted(String),
    /// Stopped for this session, after three failures in a minute.
    Suspended(Suspension),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Suspension {
    /// It went past its memory cap.
    OutOfMemory,
    /// It trapped.
    Crashed,
    /// It ran past its deadline.
    TooSlow,
    /// A plugin it depends on, by name, is off or missing.
    Needs(String),
    /// It failed for a reason only the helper knows, in its own words: an
    /// activation that returned a status, a module that didn't instantiate, an
    /// answer the ABI refused. The sentence comes from the runtime, and the
    /// plugin's log has it too.
    Failed(String),
}

impl Status {
    /// The status as the page words it.
    pub fn text(&self) -> String {
        match self {
            Status::Off => "Off".into(),
            Status::Idle => "Idle".into(),
            Status::Running => "Running".into(),
            Status::Updating => "Updating".into(),
            Status::Faulted(why) => format!("Faulted: {why}"),
            Status::Suspended(Suspension::OutOfMemory) => "Suspended: ran out of memory".into(),
            Status::Suspended(Suspension::Crashed) => "Suspended: kept crashing".into(),
            Status::Suspended(Suspension::TooSlow) => "Suspended: too slow to answer".into(),
            Status::Suspended(Suspension::Needs(name)) => format!("Suspended: needs {name}"),
            Status::Suspended(Suspension::Failed(why)) => format!("Suspended: {why}"),
        }
    }

    pub fn tone(&self) -> Tone {
        match self {
            Status::Running => Tone::Success,
            Status::Faulted(_) | Status::Suspended(_) => Tone::Danger,
            Status::Off | Status::Idle | Status::Updating => Tone::Muted,
        }
    }
}

/// A newer version of an installed plugin.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Update {
    pub version: String,
    /// What the registry says this version changed, in a line; empty when it
    /// says nothing.
    pub changes: String,
    /// Capabilities it adds, which need the user's consent again: updating
    /// then shows the review, and is otherwise one click.
    pub adds: Vec<String>,
}

/// Where a plugin was installed from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Origin {
    Marketplace,
    #[default]
    Url,
    /// Loaded from a folder, as Advanced → Load folder does: it reloads when
    /// its files change.
    Folder,
}

/// A host a plugin may, or may not, connect to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grant {
    /// The host, or a glob as `*.cdn.example.com`.
    pub host: String,
    /// Granted by accepting the install, as its manifest declares it.
    pub declared: bool,
    /// Allowed, or denied, in the popup.
    pub allowed: bool,
    /// Stored in `grants.json`, rather than kept for this session.
    pub remembered: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogLine {
    /// When, as `14:02:11`.
    pub at: String,
    pub text: String,
    pub error: bool,
}

/// The marketplace's catalog. It's fetched only while the page is open, and
/// dropped when it closes.
#[derive(Clone, Debug, Default)]
pub enum Catalog {
    /// Not asked for since the page opened.
    #[default]
    Unloaded,
    Loading,
    Failed(String),
    /// The listings, held in one `Arc` so that the copy the page draws from
    /// costs a pointer rather than every row.
    Ready(Arc<[Listing]>),
}

/// What a marketplace entry is: the catalog lists plugins and themes
/// together, as `kind` in its entries says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Plugin,
    /// A `theme.json` package: no code and no permissions. This page lists
    /// only plugins; a theme's listing is for the page that installs themes.
    Theme,
}

/// A plugin or a theme in the marketplace.
#[derive(Clone, Debug, Default)]
pub struct Listing {
    pub kind: Kind,
    pub id: String,
    pub name: String,
    pub description: String,
    pub author: String,
    pub version: String,
    pub category: String,
    pub tags: Vec<String>,
    /// The address of its icon in the registry repository.
    pub icon: Option<String>,
    /// A maintainer read its source and permissions before listing it.
    pub reviewed: bool,
    pub capabilities: Vec<String>,
    pub network: Vec<String>,
    /// The plugins it ports, and how their settings come over: see
    /// [`crate::bring`].
    pub ported_from: Vec<crate::bring::Original>,
    pub import: Option<Arc<crate::bring::Spec>>,
}

impl Listing {
    /// What it reaches, in short, as `messages, 1 host`.
    pub fn reach(&self) -> String {
        reach(&self.capabilities, &self.network)
    }

    /// Whether `query` is in its name, description, author or tags,
    /// ignoring case.
    pub fn matches(&self, query: &str) -> bool {
        let query = query.trim().to_lowercase();
        query.is_empty()
            || [&self.name, &self.description, &self.author]
                .into_iter()
                .chain(&self.tags)
                .any(|text| text.to_lowercase().contains(&query))
    }
}

/// Installing a plugin: fetching it, then the review, which asks for
/// consent before anything is stored or run.
#[derive(Clone, Debug, Default)]
pub enum Find {
    #[default]
    Idle,
    Fetching {
        url: String,
        step: Step,
    },
    Failed {
        url: String,
        error: FetchError,
    },
    Review(Box<Review>),
    Installing {
        name: String,
    },
}

/// Where one marketplace install or update stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Progress {
    /// Its repository is being read.
    Fetching,
    /// Read, and its review waits behind another that is open.
    Waiting,
    /// Said yes to, and being written.
    Installing,
    /// Written. The row then lists it as installed.
    Installed,
    /// Why it wasn't, in words a person reads.
    Failed(String),
}

/// A run of installs started from a selection, and what became of each.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bulk {
    pub rows: Vec<BulkRow>,
    /// Each one that goes in is turned on.
    pub turn_on: bool,
}

pub use icebreak_plugins_store::review::{Dependency, Review};

/// The budgets and idle times Advanced offers.
///
/// They are [`icebreak_plugin_api::limits`]'s own arrays, re-exported so the
/// page draws the same steps the runtime snaps to.
pub use icebreak_plugin_api::limits::{IDLE_MINUTES, MEMORY_BUDGETS};

#[cfg(test)]
mod tests;
