//! Settings → Plugins, from the application's side: what the page shows, and
//! (the behaviour is in the plugins area; this file holds the types)

use super::super::{Action as AppAction, Application, Effect as AppEffect, prelude::*};
use super::Action as PluginAction;
use crate::plugins::installing;
use crate::plugins::marketplace::{self, Catalog as Registry};
use crate::plugins::page::{
    self, Bulk, BulkRow, BulkState, Catalog, FetchError, Find, Helper, Progress, Request, Step,
};
use crate::plugins::spawn;
use icebreak_plugin_api::PluginId;
use icebreak_plugin_api::capability::{HostPattern, Permissions};
use std::sync::{Arc, Weak};

/// What Settings → Plugins is in the middle of, which the runtime's view doesn't
/// hold: the fetch, its review, and the marketplace behind the catalog tab.
#[derive(Default)]
pub struct PageState {
    pub find: Find,
    /// What a review shows, kept until Install asks the store to write it.
    pub fetched: Option<installing::Fetched>,
    /// The marketplace tab's state, and the registry whose entries it lists.
    /// Both exist only while the page is open: `Request::Close` drops them, and
    /// the icons' bytes with them.
    pub catalog: Catalog,
    pub registry: Option<Arc<Registry>>,
    /// What each fetch the marketplace started is for, by the address it
    /// fetches, so its answer is checked against the entry that named it.
    /// They run side by side: browsing goes on while some are read.
    pub asks: std::collections::BTreeMap<String, Ask>,
    /// Where each marketplace install or update stands, by plugin id.
    pub progress: std::collections::BTreeMap<String, Progress>,
    /// Fetched plugins whose review waits for the one that is open: the
    /// review shows one at a time.
    pub ready: std::collections::VecDeque<Ready>,
    /// A marketplace plugin that asks for nothing risky installs without a
    /// review (Advanced's switch).
    pub skip_review: bool,
    /// A plugin installed from the marketplace or a URL turns on once it is
    /// written (Advanced's switch); an update never does.
    pub turn_on_installed: bool,
    /// The review that is open was said yes to, and is written by
    /// [`Request::Write`].
    pub confirmed: bool,
    /// The run of installs a selection asked for.
    pub bulk: Option<BulkRun>,
    /// Whether the registry was asked for since the page opened, so that
    /// showing the tab again doesn't fetch it twice.
    pub asked: bool,
    /// Whether the page that asked for the marketplace is open. A catalog
    /// that arrives after it closed is dropped rather than held: nothing of
    /// the marketplace outlives the page.
    pub open: bool,
    /// The plugins Update all has yet to update, in the order it goes: each
    /// starts when the one before was installed, and a plugin whose update
    /// needs the person's review, or fails, ends the rest.
    pub updating: Vec<String>,
    /// When the registry the page holds was read: an update goes by what the
    /// registry says now, not by a copy read when the page opened.
    pub read_at: Option<std::time::Instant>,
    /// The registry is being read again, on an update's or a return to the
    /// page, while the list goes on showing the copy it has.
    pub refreshing: bool,
    /// The updates pressed while it is read again, started when it lands.
    pub after_refresh: Vec<Then>,
    /// Bringing plugins over from another client.
    pub bring: BringState,
}

/// Bringing plugins over: what was read (only when the person asked), the
/// plugins still to bring, one at a time, and how each went. Dropped with
/// `Request::ForgetClients` and when the page closes.
#[derive(Default)]
pub struct BringState {
    pub reviewed: Weak<Registry>,
    pub view: page::BringView,
    pub queue: std::collections::VecDeque<page::BringItem>,
    pub current: Option<page::BringItem>,
    pub total: usize,
    pub done: Vec<page::Brought>,
    pub powerful: bool,
}

/// An update waiting on a fresh read of the registry.
pub enum Then {
    One(String),
    All,
    Many(Vec<String>),
}

/// A registry copy older than this is read again before an update goes by it.
pub const CATALOG_FRESH: std::time::Duration = marketplace::FRESH_FOR;
/// A page the person comes back to reads the registry again past this age.
pub const CATALOG_REVISIT: std::time::Duration = std::time::Duration::from_secs(5 * 60);

/// A fetched plugin and the review it waits to show.
pub struct Ready {
    pub fetched: installing::Fetched,
    pub review: page::Review,
}

/// A selection's installs: what is left to start, and how each row stands.
pub struct BulkRun {
    pub reviewed: Weak<Registry>,
    pub rows: Vec<BulkRow>,
    pub queue: std::collections::VecDeque<String>,
    pub turn_on: bool,
}

impl BulkRun {
    pub fn state(&mut self, id: &str, state: BulkState) {
        if let Some(row) = self.rows.iter_mut().find(|row| row.id == id) {
            row.state = state;
        }
    }
}

impl PageState {
    // Bind a whole selection to the catalog the person saw without keeping
    // listings or icons alive when the page closes.
    pub fn reviewed_catalog(&self) -> Weak<Registry> {
        self.registry
            .as_ref()
            .map(Arc::downgrade)
            .unwrap_or_default()
    }

    pub fn reviewed_entry(&self, ask: &Ask) -> Result<(&Registry, &marketplace::Entry), String> {
        let registry = self
            .registry
            .as_ref()
            .ok_or("the marketplace was closed before it was read")?;
        let selection = match ask {
            Ask::Bulk { .. } => {
                let run = self.bulk.as_ref().ok_or("the selection was closed")?;
                Some(&run.reviewed)
            }
            Ask::Bring { .. } => Some(&self.bring.reviewed),
            _ => None,
        };
        if selection.is_some_and(|seen| !seen.ptr_eq(&Arc::downgrade(registry))) {
            return Err("the marketplace changed, review the selection again".into());
        }
        let entry = registry
            .entry(ask.id())
            .ok_or("the marketplace doesn't list it")?;
        Ok((registry, entry))
    }

    pub fn check_selection<'a>(
        &self,
        ask: &Ask,
        entry: &marketplace::Entry,
        blocks: bool,
        capabilities: &[String],
        mut network: impl Iterator<Item = &'a String>,
    ) -> Result<(), String> {
        if blocks
            || capabilities
                .iter()
                .any(|cap| !entry.capabilities.contains(cap))
            || network.any(|host| !entry.network.contains(host))
        {
            return Err(format!(
                "{} asks for more than the marketplace lists for it, so it was skipped",
                entry.name
            ));
        }
        if matches!(ask, Ask::Bring { .. })
            && !self.bring.powerful
            && page::has_powerful(capabilities)
        {
            return Err("it asks for a powerful permission, and the box saying you understand wasn't ticked".into());
        }
        Ok(())
    }

    pub fn verified_review(
        &self,
        ask: &Ask,
        fetched: &installing::Fetched,
    ) -> Result<(page::Review, Permissions), String> {
        let id = ask.id();
        if fetched.id.as_str() != id {
            return Err(format!("Expected {id}, received {}", fetched.id));
        }
        let (mut review, permissions) = fetched.review_and_permissions();
        let permissions = permissions.ok_or("the plugin manifest could not be read")?;
        // A URL install updates from its own source, even if a listing shares its id.
        if matches!(ask, Ask::Update { listed: false, .. }) {
            return Ok((review, permissions));
        }
        let (registry, entry) = self.reviewed_entry(ask)?;
        registry.verify(entry, fetched)?;
        if matches!(ask, Ask::Bulk { .. } | Ask::Bring { .. }) {
            self.check_selection(
                ask,
                entry,
                review.blocks,
                &review.capabilities,
                review.network.iter(),
            )?;
        } else {
            review.reviewed = true;
            review.icon = entry.icon.as_ref().map(|_| marketplace::icon_url(id));
            if review.authors.is_empty() {
                review.authors.clone_from(&entry.authors);
            }
            if ask.is_update() {
                review.changes.clone_from(&entry.changes);
            }
        }
        Ok((review, permissions))
    }

    /// Sets the rows of a selection's run as they are, for the window's tests
    /// to draw each state a run passes through without fetching anything.
    #[doc(hidden)]
    pub fn show_bulk_rows(&mut self, rows: Vec<BulkRow>, turn_on: bool) {
        self.bulk = Some(BulkRun {
            reviewed: Weak::new(),
            rows,
            queue: std::collections::VecDeque::new(),
            turn_on,
        });
    }
}

/// What a fetch the page started is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    Install {
        id: String,
    },
    Update {
        id: String,
        /// It fetches the marketplace entry's pin, and is checked against
        /// that entry. Otherwise it fetches the install's own source (a URL
        /// install, which an entry sharing its id doesn't take over), which
        /// no entry vouches for or refuses.
        listed: bool,
    },
    /// One of a selection's: no review of its own, the selection's was read.
    Bulk {
        id: String,
    },
    /// One plugin of those being brought over from another client.
    Bring {
        id: String,
    },
}

impl Ask {
    pub fn id(&self) -> &str {
        match self {
            Ask::Install { id } | Ask::Update { id, .. } | Ask::Bulk { id } | Ask::Bring { id } => {
                id
            }
        }
    }

    pub fn is_update(&self) -> bool {
        matches!(self, Ask::Update { .. })
    }
}
