//! Settings → Plugins, from the application's side: what the page shows, and
//! what its requests do.
//!
//! The page reaches the runtime through [`icebreak_app_state::plugins::page::Source`], which
//! the interface's half (`src/ui/plugin_settings.rs`) implements over
//! [`Application::plugins_page`]; a request comes back here as an [`Action`], so
//! the runtime stays the only writer of a plugin's state.
//!
//! [`Application::plugins_page`] is a copy of what the runtime knows, taken when
//! the page draws itself: the page holds no lock and nothing is kept while it's
//! closed. With no plugin enabled there is no runtime either, and the page's one
//! question is whether plugins could run at all.

use super::Action as PluginAction;
use crate::prelude::*;
use icebreak_app_state::plugins::installing;
use icebreak_app_state::plugins::marketplace::{self, Catalog as Registry};
use icebreak_app_state::plugins::page::{
    self, Bulk, BulkRow, BulkState, Catalog, FetchError, Find, Helper, Progress, Request, Step,
};
use icebreak_app_state::plugins::spawn;
use icebreak_app_state::state::plugins::page::{
    Ask, BringState, BulkRun, CATALOG_FRESH, CATALOG_REVISIT, Ready, Then,
};
use icebreak_app_state::{Action as AppAction, Application, Effect as AppEffect};
use icebreak_plugin_api::PluginId;
use icebreak_plugin_api::capability::HostPattern;
use std::sync::Arc;

/// What the window asks of this area.
pub trait PluginsPageQueries {
    /// What Settings → Plugins shows: a row per installed plugin, what each is
    /// doing, and what the helper is doing.
    fn plugins_page(&self) -> page::View;
    /// A plugin's settings, for the window to test its manifest's menu rows
    /// against.
    fn plugin_setting_values(&self, plugin: &str) -> Option<serde_json::Value>;
}

#[doc(hidden)]
pub trait PluginsPageActions {
    /// Carries out what the page asked for, and hands back what the interface
    /// has to do about it.
    ///
    /// An install, a removal, a switch or a folder loaded changes which
    /// plugins are on, so what the window draws for them is checked here too,
    /// with the click, rather than only when the statuses arrive.
    fn plugins_page_request(&mut self, request: Request) -> Vec<AppEffect>;
    /// Applies one setting's change, which the runtime makes true at once: the
    /// value is checked as the form declares it, stored, and handed to the
    /// running instance.
    /// Whether a plugin's menu rows follow one of its settings.
    fn plugin_menus_follow_settings(&self, plugin: &str) -> bool;
    /// What a fetch found, or why it found nothing: the notice's answer.
    fn plugins_fetched(
        &mut self,
        url: String,
        result: Result<installing::Fetched, String>,
    ) -> Vec<AppEffect>;
    /// The marketplace was read, or it couldn't be: its listings take the
    /// place of the tab's spinner, and a plugin the registry took down for a
    /// security reason is said where the person is looking.
    fn plugins_catalog_read(
        &mut self,
        source: String,
        result: Result<Box<Registry>, String>,
    ) -> Vec<AppEffect>;
    /// The window came back to the front with the page open: a registry copy
    /// read some minutes ago is read again, so the list and the updates it
    /// offers are what the registry holds now.
    fn plugins_catalog_revisit(&mut self) -> Vec<AppEffect>;
    /// The pictures the marketplace's rows ask for: an icon's address is
    /// decoded from the catalog's own bytes here, so a row off screen costs
    /// nothing and a picture is made only where it shows. Everything else goes
    /// on to the backend, which is what fetches pictures from the network.
    #[cfg(feature = "plugins")]
    fn plugin_icons(&mut self, urls: Vec<String>) -> Vec<String>;
}

#[doc(hidden)]
pub trait PluginsPageHelpers {
    fn plugins_page_answer(&mut self, request: Request) -> Vec<AppEffect>;
    /// Starts bringing the ticked plugins over: one at a time, each fetched
    /// at the commit its listing pins and checked against it, as an install
    /// from the marketplace is. The ticked list was the review.
    fn plugins_bring(&mut self, items: Vec<page::BringItem>, powerful: bool) -> Vec<AppEffect>;
    /// Takes the next plugin to bring, and fetches it, or finishes at once
    /// when it is installed already. With none left, the summary shows.
    fn plugins_bring_next(&mut self) -> Vec<AppEffect>;
    fn plugins_bring_failed(&mut self, item: page::BringItem, why: String);
    /// A plugin being brought was fetched, or wasn't: it is checked against
    /// its listing and installed, then turned on and set up, and the next
    /// one is fetched.
    fn plugins_bring_fetched(
        &mut self,
        ask: &Ask,
        result: Result<installing::Fetched, String>,
    ) -> Vec<AppEffect>;
    /// An installed plugin being brought: turned on, and given the settings
    /// its map made of theirs, each checked by the setting's own rules. A
    /// number past a setting's range is brought to its nearest end.
    fn plugins_bring_finish(&mut self, item: page::BringItem, already: bool) -> Vec<AppEffect>;
    /// What one Advanced picker asks for: the pair in force with one number
    /// changed, kept in `budget.json` and sent to a helper that is running.
    ///
    /// The choice applies now even when it couldn't be written down, so a save
    /// that failed is a notice and not a refusal. With no plugin runtime there
    /// is nothing to keep and nothing to tell: the picker moves and changes
    /// nothing, and the page keeps showing the defaults.
    fn plugins_set_limits(
        &mut self,
        change: impl FnOnce(icebreak_plugin_api::limits::Limits) -> icebreak_plugin_api::limits::Limits,
    ) -> Vec<AppEffect>;
    /// Takes back one of a plugin's permissions, from its page.
    ///
    /// A host is the one the gate holds: taking it back refuses the plugin's
    /// next request for it, and refuses the requests already waiting about it.
    /// A capability is the manifest's, which the page only reads.
    fn plugins_revoke(&mut self, plugin: &str, permission: &page::Permission) -> Vec<AppEffect>;
    fn plugins_set_setting(
        &mut self,
        plugin: &str,
        edit: icebreak_app_state::plugins::settings::Edit,
    );
    /// Hands a widget's input to the plugin that drew it.
    fn plugins_setting_widget(&mut self, plugin: &str, key: &str, id: &str, value: &str);
    /// Asks the runtime to read a plugin out of its repository. The answer
    /// arrives as a notice on the application's own event path, so the window
    /// never waits on a fetch.
    ///
    /// One the marketplace asked for (`ask`) runs beside the others and keeps
    /// to its own row's progress; Add from URL (none) is the page's one fetch,
    /// and shows in the page.
    fn plugins_find(&mut self, url: String, ask: Option<Ask>);
    /// A fetch the marketplace asked for failed: its row says why, and the
    /// page shows the reason where the person is looking. A selection's goes
    /// on to its next plugin and keeps the reason for its summary.
    fn plugins_fetch_failed(&mut self, ask: Option<&Ask>, url: String, error: FetchError);
    /// A marketplace plugin was read: it is checked against the entry that
    /// named it, and then installed or put up for review.
    fn plugins_marketplace_fetched(
        &mut self,
        ask: Ask,
        url: String,
        fetched: installing::Fetched,
        effects: &mut Vec<AppEffect>,
    );
    /// Puts a fetched plugin's review up, or behind the one that is open.
    fn plugins_review_ready(&mut self, fetched: installing::Fetched, review: page::Review);
    /// Opens the next waiting review when none is open.
    fn plugins_promote_review(&mut self);
    /// Writes a fetched plugin without a review of its own, and says how the
    /// row's install went. Whether it went in.
    fn plugins_install_fetched(
        &mut self,
        fetched: installing::Fetched,
        id: &str,
        effects: &mut Vec<AppEffect>,
    ) -> bool;
    /// Update all: starts the plugins that have an update and ask for nothing
    /// new (their capabilities, as the row says, and the review of one that
    /// turns out to ask for a host or memory shows when its turn comes).
    fn plugins_update_all(&mut self) -> Vec<AppEffect>;
    /// Update all, or those of `only`.
    fn plugins_update_these(&mut self, only: Option<&[String]>) -> Vec<AppEffect>;
    /// Starts the next plugin Update all has, if any.
    fn plugins_update_next(&mut self);
    /// An update that needs the person's review ends Update all: what is left
    /// of it is theirs to update from the rows, and it says so.
    fn stop_updating_all(&mut self, name: &str);
    /// Reads the registry again in the background. Whether it was asked: it is
    /// not when there is no plugin system, and it is already when one is
    /// being read.
    fn plugins_catalog_refresh(&mut self) -> bool;
    /// An update, or Update all: by what the registry says now. A copy read a
    /// minute ago or more is read again first (once, for any number of
    /// updates pressed meanwhile), and the update starts when it lands.
    fn plugins_update_fresh(&mut self, then: Then) -> Vec<AppEffect>;
    fn plugins_update_then(&mut self, then: Then) -> Vec<AppEffect>;
    /// Reads the marketplace when the page opens, once per time it is open. A
    /// forced ask is the tab's own: showing it again after a failure tries
    /// again.
    fn plugins_catalog_ask(&mut self, forced: bool) -> Vec<AppEffect>;
    /// The page opened: the marketplace is read if it isn't already.
    fn plugins_catalog_open(&mut self) -> Vec<AppEffect>;
    /// The page closed: the catalog, its entries and its icons' bytes go, and
    /// so do the decoded pictures the rows asked for. Only the disk snapshot stays.
    fn plugins_catalog_close(&mut self) -> Vec<AppEffect>;
    /// Drops the pictures the marketplace's rows had decoded, which were only
    /// ever on screen while the page was open.
    fn forget_plugin_icons(&mut self) -> bool;
    /// A marketplace row's Install: the entry it lists pins a commit and a
    /// hash, and the fetch that follows is checked against both.
    fn plugins_install_listed(&mut self, plugin: &str) -> Vec<AppEffect>;
    /// Update: the marketplace's entry pins the commit to go to; a plugin from
    /// a URL is fetched again at its own ref, and its own source, since no
    /// registry lists it (`docs/plugins/host.md`: URL installs stay manual).
    fn plugins_update(&mut self, plugin: &str) -> Vec<AppEffect>;
    /// Why nothing can be installed, or a folder loaded, when the plugin
    /// system isn't open. A run started with `--no-plugins` is the person's own
    /// choice, so it says so rather than blaming a system that didn't fail.
    fn plugins_unavailable(&self, then: &str) -> String;
    /// Writes what the review showed into the store, which is what Install
    /// means. The page then lists it, and nothing is running until it is
    /// enabled.
    fn plugins_install(&mut self) -> Vec<AppEffect>;
    /// A selection's installs: those already installed or no longer listed
    /// are passed over with the reason, and the rest go one after another.
    fn plugins_bulk_start(&mut self, plugins: &[String], turn_on: bool) -> Vec<AppEffect>;
    /// Starts the selection's next plugin, when none of it is being read.
    fn plugins_bulk_next(&mut self);
    /// Stops what a selection has not started; once it is over, dismisses its
    /// summary.
    fn plugins_bulk_end(&mut self) -> Vec<AppEffect>;
    /// Writes a `.luau` file the person picked into the store.
    ///
    /// The plugin it becomes is installed and off: nothing runs until they
    /// enable it, which is the choice the row offers next.
    fn plugins_install_file(&mut self, path: &std::path::Path) -> Vec<AppEffect>;
    /// Installs a plugin from a folder and watches it, so a save in that folder
    /// reloads it: the development loop.
    fn plugins_load_folder(&mut self, folder: &std::path::Path) -> Vec<AppEffect>;
    /// Removes a plugin from the store, and its data when asked.
    fn plugins_remove(&mut self, plugin: &str, delete_data: bool) -> Vec<AppEffect>;
    /// Goes back to the version an install replaced.
    fn plugins_roll_back(&mut self, plugin: &str) -> Vec<AppEffect>;
}

/// Whether a selection's row has its answer.
fn bulk_done(state: &BulkState) -> bool {
    matches!(
        state,
        BulkState::Installed | BulkState::Skipped(_) | BulkState::Failed(_)
    )
}
impl PluginsPageQueries for Application {
    fn plugins_page(&self) -> page::View {
        let mut view = match self.state.plugins.as_deref() {
            Some(plugins) => plugins.page(),
            None => page::View {
                helper: if spawn::program().is_ok() {
                    Helper::Stopped
                } else {
                    Helper::Missing
                },
                ..page::View::default()
            },
        };
        // The fetch and its review are the page's own: the runtime's view can't
        // hold a plugin that isn't installed yet.
        view.find = self.plugin_page.find.clone();
        view.progress = self.plugin_page.progress.clone();
        view.bulk = self.plugin_page.bulk.as_ref().map(|run| Bulk {
            rows: run.rows.clone(),
            turn_on: run.turn_on,
        });
        view.catalog = self.plugin_page.catalog.clone();
        view.bring = self.plugin_page.bring.view.clone();
        // What the registry lists is what makes a plugin's origin The
        // marketplace, and what says whether a newer commit is listed. It is
        // read here rather than kept in the row, so a page with no catalog
        // says nothing about a marketplace it hasn't read.
        if let Some(registry) = &self.plugin_page.registry {
            registry.describe(&mut view.installed);
        }
        // What "Turn them back on" would restore is safe mode's, not the
        // runtime's: it outlives the plugins being off.
        view.all_off = self.plugins_all_off();
        // The routes a plugin's page lists name their channel or server.
        for plugin in &mut view.installed {
            for route in &mut plugin.rates {
                route.route = self.route_words(&route.route);
            }
        }
        view
    }

    fn plugin_setting_values(&self, plugin: &str) -> Option<serde_json::Value> {
        let plugin = PluginId::parse(plugin).ok()?;
        self.state.plugins.as_ref()?.setting_values(&plugin)
    }
}

impl PluginsPageActions for Application {
    fn plugins_page_request(&mut self, request: Request) -> Vec<AppEffect> {
        let mut effects = self.plugins_page_answer(request);
        effects.extend(self.plugins_interface_moved());
        effects
    }

    fn plugin_menus_follow_settings(&self, plugin: &str) -> bool {
        self.state.plugins.as_ref().is_some_and(|plugins| {
            plugins
                .interfaces()
                .iter()
                .any(|manifest| manifest.id == plugin && manifest.menus_follow_settings())
        })
    }

    fn plugins_fetched(
        &mut self,
        url: String,
        result: Result<installing::Fetched, String>,
    ) -> Vec<AppEffect> {
        let ask = self.plugin_page.asks.remove(&url);
        if let Some(ask @ Ask::Bring { .. }) = &ask {
            return self.plugins_bring_fetched(ask, result);
        }
        let mut effects = Vec::new();
        match result {
            Ok(fetched) => {
                let Some(ask) = ask else {
                    // Add from URL: nothing reviewed it, and the dialog says so.
                    if matches!(self.plugin_page.find, Find::Fetching { .. }) {
                        self.plugin_page.find = Find::Idle;
                    }
                    let review = fetched.review();
                    self.plugins_review_ready(fetched, review);
                    return effects;
                };
                self.plugins_marketplace_fetched(ask, url, fetched, &mut effects);
            }
            Err(error) => {
                self.plugins_fetch_failed(ask.as_ref(), url, FetchError::Unreachable(error));
            }
        }
        // A selection's next plugin starts once this one has an answer.
        if self.plugin_page.bulk.is_some() {
            self.plugins_bulk_next();
        }
        effects
    }

    fn plugins_catalog_read(
        &mut self,
        source: String,
        result: Result<Box<Registry>, String>,
    ) -> Vec<AppEffect> {
        let refreshed = std::mem::take(&mut self.plugin_page.refreshing);
        let waiting = std::mem::take(&mut self.plugin_page.after_refresh);
        // The page may have closed while the registry was being read. Holding
        // the answer then would keep the catalog, its entries and its icons
        // alive with no page to show them, which is exactly what closing it is
        // for.
        if !self.plugin_page.open {
            tracing::debug!(%source, "the marketplace arrived after its page closed, so it wasn't kept");
            return Vec::new();
        }
        match result {
            Ok(registry) => {
                for refused in &registry.refused {
                    tracing::warn!(%source, %refused, "the marketplace lists an entry Icebreak refused");
                }
                let installed = self.plugins_page().installed;
                if let Some(warning) = registry.warnings(&installed).into_iter().next() {
                    self.state.notice = Some(warning);
                }
                self.plugin_page.catalog = Catalog::Ready(Arc::clone(&registry.listings));
                self.plugin_page.read_at = std::time::Instant::now().checked_sub(registry.age());
                self.plugin_page.registry = Some(Arc::from(registry));
            }
            // Read again and it failed: the list keeps the copy it has, and an
            // update goes by that, as it would have without the second read.
            Err(error) if refreshed && self.plugin_page.registry.is_some() => {
                self.state.notice = Some(format!(
                    "The marketplace couldn't be read again ({error}), so this is the copy \
                     read earlier."
                ));
            }
            Err(error) => {
                self.plugin_page.catalog = Catalog::Failed(error);
                self.plugin_page.registry = None;
            }
        }
        let mut effects = Vec::new();
        for then in waiting {
            if let Then::One(plugin) = &then {
                self.plugin_page.progress.remove(plugin);
            }
            effects.extend(self.plugins_update_then(then));
        }
        effects
    }

    fn plugins_catalog_revisit(&mut self) -> Vec<AppEffect> {
        let old = self
            .plugin_page
            .read_at
            .is_some_and(|at| at.elapsed() > CATALOG_REVISIT);
        if self.plugin_page.open
            && self.plugin_page.registry.is_some()
            && old
            && self.plugins_catalog_refresh()
        {
            return vec![AppEffect::Plugin(crate::Effect::Page)];
        }
        Vec::new()
    }

    #[cfg(feature = "plugins")]
    fn plugin_icons(&mut self, urls: Vec<String>) -> Vec<String> {
        let Some(registry) = self.plugin_page.registry.clone() else {
            return urls;
        };
        let mut rest: Vec<String> = Vec::with_capacity(urls.len());
        for url in urls {
            if marketplace::icon_id(&url).is_none() {
                rest.push(url);
                continue;
            }
            if self.state.pictures.contains_key(&url) {
                continue;
            }
            let Some(bytes) = registry.icon(&url) else {
                continue;
            };
            let Some(picture) = icebreak_app_state::chat::decode_picture(
                &bytes,
                marketplace::ICON_SIDE,
                marketplace::ICON_SIDE,
            ) else {
                tracing::warn!(%url, "a marketplace icon isn't a picture this build can read");
                continue;
            };
            self.keep_picture(url, Arc::new(picture));
        }
        rest
    }
}

impl PluginsPageHelpers for Application {
    fn plugins_page_answer(&mut self, request: Request) -> Vec<AppEffect> {
        match request {
            Request::SetEnabled { plugin, enabled } => match PluginId::parse(&plugin) {
                // The state it settles in comes back as `Effect::Plugin` with a
                // status, which redraws the row: nothing is guessed here.
                Ok(plugin) => self.dispatch(AppAction::Plugin(PluginAction::SetEnabled {
                    plugin,
                    enabled,
                })),
                Err(error) => {
                    tracing::warn!(%error, %plugin, "the plugin page asked about a name that isn't a plugin id");
                    Vec::new()
                }
            },
            Request::Restart { plugin } => self.plugins_restart(&plugin),
            // The page is open or closed. The view is a copy taken when it
            // draws, so nothing is held or sampled in between either way; the
            // marketplace is the one thing that is: it is read while the page
            // is open and dropped when it closes.
            Request::Open => self.plugins_catalog_open(),
            Request::Close => self.plugins_catalog_close(),
            Request::LoadCatalog => self.plugins_catalog_ask(true),
            Request::Install { plugin } => self.plugins_install_listed(&plugin),
            Request::Update { plugin } => self.plugins_update_fresh(Then::One(plugin)),
            Request::UpdateAll => self.plugins_update_fresh(Then::All),
            Request::UpdateMany { plugins } => self.plugins_update_fresh(Then::Many(plugins)),
            Request::InstallMany { plugins, turn_on } => self.plugins_bulk_start(&plugins, turn_on),
            Request::EndBulk => self.plugins_bulk_end(),
            Request::SkipReview(skip) => {
                self.plugin_page.skip_review = skip;
                Vec::new()
            }
            Request::TurnOnInstalled(on) => {
                self.plugin_page.turn_on_installed = on;
                Vec::new()
            }
            Request::Find { url } => {
                self.plugins_find(url, None);
                vec![AppEffect::Plugin(crate::Effect::Page)]
            }
            Request::Confirm => {
                // Nothing to install: the page's Install button without a review
                // behind it, which asks for nothing rather than redrawing.
                if self.plugin_page.fetched.is_none() || self.plugin_page.confirmed {
                    return Vec::new();
                }
                // Said yes: the row says it is installing now, and the write
                // follows as `Request::Write`, once that has been drawn.
                if let Find::Review(review) = &self.plugin_page.find {
                    let name = review.name.clone();
                    if let Some(progress) = self.plugin_page.progress.get_mut(&review.id) {
                        *progress = Progress::Installing;
                    }
                    self.plugin_page.find = Find::Installing { name };
                }
                self.plugin_page.confirmed = true;
                vec![AppEffect::Plugin(crate::Effect::Page)]
            }
            Request::Write => {
                if !std::mem::take(&mut self.plugin_page.confirmed) {
                    return Vec::new();
                }
                let mut effects = self.plugins_install();
                self.plugins_promote_review();
                effects.push(AppEffect::Plugin(crate::Effect::Page));
                effects
            }
            Request::Cancel => {
                self.plugin_page.updating.clear();
                if let Find::Review(review) = &self.plugin_page.find {
                    self.plugin_page.progress.remove(&review.id);
                }
                self.plugin_page.find = Find::Idle;
                self.plugin_page.fetched = None;
                self.plugin_page.confirmed = false;
                self.plugins_promote_review();
                vec![AppEffect::Plugin(crate::Effect::Page)]
            }
            Request::Uninstall {
                plugin,
                delete_data,
            } => self.plugins_remove(&plugin, delete_data),
            Request::RollBack { plugin } => self.plugins_roll_back(&plugin),
            Request::InstallFile(path) => self.plugins_install_file(&path),
            // Taking something back from a plugin's page takes effect on its
            // next request, not on the next start: the gate asks every time.
            Request::Revoke { plugin, permission } => self.plugins_revoke(&plugin, &permission),
            // The development loop: a folder that reloads as its files change.
            Request::LoadFolder(path) => self.plugins_load_folder(&path),
            // A setting changed: the runtime applies it, writes it down and tells
            // a running instance, so it takes effect with no restart. The page
            // draws itself again either way, because a value the form refused
            // says why under its field.
            Request::Setting { plugin, edit } => {
                self.plugins_set_setting(&plugin, edit);
                let mut effects = vec![AppEffect::Plugin(crate::Effect::Page)];
                // Menu rows that follow its settings are built again.
                if self.plugin_menus_follow_settings(&plugin) {
                    effects.push(AppEffect::Plugin(crate::Effect::Interface));
                }
                effects
            }
            // The person used a widget a widget setting draws. It holds no value
            // to store; the plugin hears about it the way it hears about a
            // change, and draws its answer itself.
            Request::SettingWidget {
                plugin,
                key,
                id,
                value,
            } => {
                self.plugins_setting_widget(&plugin, &key, &id, &value);
                Vec::new()
            }
            // Advanced's two pickers. Each changes one number of the pair the
            // runtime holds, and the page draws itself again so it shows the
            // pair in force.
            Request::SetMemoryBudget(mib) => {
                self.plugins_set_limits(|limits| icebreak_plugin_api::limits::Limits {
                    memory_mib: mib,
                    ..limits
                })
            }
            Request::TurnAllOff => self.plugins_turn_all_off(),
            Request::TurnBackOn => self.plugins_turn_back_on(),
            Request::SetIdleMinutes(minutes) => {
                self.plugins_set_limits(|limits| icebreak_plugin_api::limits::Limits {
                    idle_minutes: minutes,
                    ..limits
                })
            }
            Request::LookForClients => {
                let found = icebreak_app_state::plugins::bring::look(
                    &icebreak_app_state::plugins::bring::Env::current(),
                );
                self.plugin_page.bring.view.problem = None;
                self.plugin_page.bring.view.found = Some(Arc::from(found));
                vec![AppEffect::Plugin(crate::Effect::Page)]
            }
            Request::ReadClientFolder(path) => {
                let bring = &mut self.plugin_page.bring.view;
                match icebreak_app_state::plugins::bring::read_chosen(&path) {
                    Ok(found) => {
                        bring.problem = None;
                        bring.found = Some(Arc::from(vec![found]));
                    }
                    Err(problem) => {
                        bring.found = None;
                        bring.problem = Some(format!("{}: {problem}.", path.display()));
                    }
                }
                vec![AppEffect::Plugin(crate::Effect::Page)]
            }
            Request::Bring { items, powerful } => self.plugins_bring(items, powerful),
            Request::ForgetClients => {
                self.plugin_page.bring = BringState::default();
                vec![AppEffect::Plugin(crate::Effect::Page)]
            }
        }
    }

    fn plugins_bring(&mut self, items: Vec<page::BringItem>, powerful: bool) -> Vec<AppEffect> {
        let reviewed = self.plugin_page.reviewed_catalog();
        let bring = &mut self.plugin_page.bring;
        if bring.current.is_some() || !bring.queue.is_empty() {
            return Vec::new();
        }
        bring.reviewed = reviewed;
        bring.total = items.len();
        bring.queue = items.into();
        bring.done.clear();
        bring.powerful = powerful;
        let mut effects = self.plugins_bring_next();
        effects.push(AppEffect::Plugin(crate::Effect::Page));
        effects
    }

    fn plugins_bring_next(&mut self) -> Vec<AppEffect> {
        let mut effects = Vec::new();
        loop {
            let Some(item) = self.plugin_page.bring.queue.pop_front() else {
                let bring = &mut self.plugin_page.bring;
                bring.current = None;
                bring.view.run = page::BringRun::Done(Arc::from(std::mem::take(&mut bring.done)));
                return effects;
            };
            let bring = &mut self.plugin_page.bring;
            bring.view.run = page::BringRun::Working {
                done: bring.total - bring.queue.len() - 1,
                total: bring.total,
                name: item.name.clone(),
            };
            let ask = Ask::Bring {
                id: item.id.clone(),
            };
            let entry = match self.plugin_page.reviewed_entry(&ask) {
                Ok((_, entry)) => entry,
                Err(why) => {
                    self.plugins_bring_failed(item, why);
                    continue;
                }
            };
            if let Some(installed) = self.plugins_page().plugin(&item.id) {
                let matches = entry.tracks(installed)
                    && installed.commit.eq_ignore_ascii_case(&entry.rev)
                    && PluginId::parse(&item.id).is_ok_and(|id| {
                        self.state
                            .plugins
                            .as_ref()
                            .is_some_and(|plugins| plugins.matches_module(&id, &entry.sha256))
                    });
                if !matches {
                    self.plugins_bring_failed(
                        item,
                        "The installed copy differs from the marketplace listing. Review it separately before turning it on.".into(),
                    );
                } else if let Err(why) = self.plugin_page.check_selection(
                    &ask,
                    entry,
                    installed.blocks,
                    &installed.capabilities,
                    installed
                        .grants
                        .iter()
                        .filter(|grant| grant.declared)
                        .map(|grant| &grant.host),
                ) {
                    self.plugins_bring_failed(item, why);
                } else {
                    effects.extend(self.plugins_bring_finish(item, true));
                }
                continue;
            }
            if self.state.plugins.is_none() {
                let why = self.plugins_unavailable("it can't be installed");
                self.plugins_bring_failed(item, why);
                continue;
            }
            let url = entry.url();
            self.plugin_page.asks.insert(url.clone(), ask);
            self.plugin_page.bring.current = Some(item);
            if let Some(plugins) = self.state.plugins.as_mut() {
                plugins.fetch(url);
            }
            return effects;
        }
    }

    fn plugins_bring_failed(&mut self, item: page::BringItem, why: String) {
        self.plugin_page.bring.done.push(page::Brought {
            id: item.id,
            name: item.name,
            theirs: item.theirs,
            result: Err(why),
            already: false,
            applied: Vec::new(),
            refused: Vec::new(),
            unknown: item.unknown,
        });
    }

    fn plugins_bring_fetched(
        &mut self,
        ask: &Ask,
        result: Result<installing::Fetched, String>,
    ) -> Vec<AppEffect> {
        let Some(item) = self
            .plugin_page
            .bring
            .current
            .take_if(|item| item.id == ask.id())
        else {
            return Vec::new();
        };
        let mut effects = Vec::new();
        let outcome = result.and_then(|fetched| {
            self.plugin_page.verified_review(ask, &fetched)?;
            let plugins = self
                .state
                .plugins
                .as_mut()
                .ok_or_else(|| "the plugin system isn't running".to_owned())?;
            plugins
                .install(&fetched.into_package())
                .map_err(|error| format!("{error:#}"))
        });
        match outcome {
            Ok(()) => effects.extend(self.plugins_bring_finish(item, false)),
            Err(why) => self.plugins_bring_failed(item, why),
        }
        effects.extend(self.plugins_bring_next());
        effects
    }

    fn plugins_bring_finish(&mut self, item: page::BringItem, already: bool) -> Vec<AppEffect> {
        let Ok(id) = PluginId::parse(&item.id) else {
            self.plugins_bring_failed(item, "its id isn't a plugin id".into());
            return Vec::new();
        };
        let (applied, refused) = match self.state.plugins.as_mut() {
            Some(plugins) => plugins.bring_settings(&id, &item.settings),
            None => (Vec::new(), Vec::new()),
        };
        let effects = self.dispatch(AppAction::Plugin(PluginAction::SetEnabled {
            plugin: id,
            enabled: true,
        }));
        self.plugin_page.bring.done.push(page::Brought {
            id: item.id,
            name: item.name,
            theirs: item.theirs,
            result: Ok(()),
            already,
            applied,
            refused,
            unknown: item.unknown,
        });
        effects
    }

    fn plugins_set_limits(
        &mut self,
        change: impl FnOnce(icebreak_plugin_api::limits::Limits) -> icebreak_plugin_api::limits::Limits,
    ) -> Vec<AppEffect> {
        let Some(plugins) = self.state.plugins.as_mut() else {
            return Vec::new();
        };
        let chosen = change(plugins.limits());
        if let Err(error) = plugins.set_limits(chosen) {
            self.state.notice = Some(format!(
                "These limits apply now, but couldn't be saved: {error:#}"
            ));
        }
        vec![AppEffect::Plugin(crate::Effect::Page)]
    }
    fn plugins_revoke(&mut self, plugin: &str, permission: &page::Permission) -> Vec<AppEffect> {
        let host = match permission {
            page::Permission::Host(host) => host,
            // A powerful capability is the person's to take back: one click,
            // and its next use asks again. Any other is the manifest's own.
            page::Permission::Capability(name) => {
                let capability = serde_json::from_value::<
                    icebreak_plugin_api::capability::Capability,
                >(serde_json::Value::String(name.clone()));
                let (Ok(id), Ok(capability)) = (PluginId::parse(plugin), capability) else {
                    return Vec::new();
                };
                if !capability.asks_first() {
                    tracing::debug!(
                        %plugin,
                        "a capability is declared by the manifest, so there is nothing to take back"
                    );
                    return Vec::new();
                }
                if let Some(plugins) = self.state.plugins.as_mut()
                    && let Err(error) = plugins.revoke_powerful(&id, capability)
                {
                    self.state.notice = Some(format!("Couldn't take {name} back: {error:#}"));
                }
                return vec![AppEffect::Plugin(crate::Effect::Page)];
            }
        };
        let (Ok(id), Ok(pattern)) = (PluginId::parse(plugin), HostPattern::parse(host)) else {
            self.state.notice = Some(format!("Couldn't take {host} back from {plugin}"));
            return Vec::new();
        };
        if let Some(plugins) = self.state.plugins.as_ref()
            && let Err(error) = plugins.revoke_host(&id, &pattern)
        {
            self.state.notice = Some(format!("Couldn't take {host} back: {error:#}"));
            return Vec::new();
        }
        // A question about the host that was just taken back has its answer:
        // nobody is going to allow what was taken away.
        let asked = self
            .state
            .plugin_consent
            .as_ref()
            .is_some_and(|ask| ask.plugin == id && ask.host == *host);
        let mut effects = if asked {
            self.close_consent()
        } else {
            Vec::new()
        };
        effects.push(AppEffect::Plugin(crate::Effect::Page));
        effects
    }

    fn plugins_set_setting(
        &mut self,
        plugin: &str,
        edit: icebreak_app_state::plugins::settings::Edit,
    ) {
        let Ok(plugin) = PluginId::parse(plugin) else {
            tracing::warn!(%plugin, "a setting changed for a name that isn't a plugin id");
            return;
        };
        if let Some(plugins) = self.state.plugins.as_mut() {
            plugins.set_setting(&plugin, edit);
        }
    }

    fn plugins_setting_widget(&mut self, plugin: &str, key: &str, id: &str, value: &str) {
        let Ok(plugin) = PluginId::parse(plugin) else {
            tracing::warn!(%plugin, "a widget answered for a name that isn't a plugin id");
            return;
        };
        if let Some(plugins) = self.state.plugins.as_mut() {
            plugins.setting_widget(&plugin, key, id, value);
        }
    }

    fn plugins_find(&mut self, url: String, ask: Option<Ask>) {
        let Some(ask) = ask else {
            self.plugin_page.fetched = None;
            let Some(plugins) = self.state.plugins.as_mut() else {
                self.plugin_page.find = Find::Failed {
                    url,
                    error: FetchError::Unavailable(
                        self.plugins_unavailable("no repository can be read"),
                    ),
                };
                return;
            };
            self.plugin_page.find = Find::Fetching {
                url: url.clone(),
                step: Step::Fetching,
            };
            plugins.fetch(url);
            return;
        };
        let id = ask.id().to_owned();
        // Pressed twice, or while it is already on its way.
        if matches!(
            self.plugin_page.progress.get(&id),
            Some(Progress::Fetching | Progress::Waiting | Progress::Installing)
        ) {
            return;
        }
        if self.state.plugins.is_none() {
            let why = self.plugins_unavailable("no repository can be read");
            self.plugin_page.progress.insert(id, Progress::Failed(why));
            return;
        }
        self.plugin_page.progress.insert(id, Progress::Fetching);
        self.plugin_page.asks.insert(url.clone(), ask);
        if let Some(plugins) = self.state.plugins.as_mut() {
            plugins.fetch(url);
        }
    }

    fn plugins_fetch_failed(&mut self, ask: Option<&Ask>, url: String, error: FetchError) {
        self.plugin_page.updating.clear();
        let Some(ask) = ask else {
            self.plugin_page.find = Find::Failed { url, error };
            self.plugin_page.fetched = None;
            return;
        };
        let id = ask.id().to_owned();
        let why = error.text();
        self.plugin_page
            .progress
            .insert(id.clone(), Progress::Failed(why.clone()));
        // A selection's reason is in its summary, and a single install's on
        // its row: the page itself has nothing new in it, where the person
        // may be scrolled to somewhere else.
        if let Some(run) = self.plugin_page.bulk.as_mut() {
            run.state(&id, BulkState::Failed(why));
        }
    }

    fn plugins_marketplace_fetched(
        &mut self,
        ask: Ask,
        url: String,
        fetched: installing::Fetched,
        effects: &mut Vec<AppEffect>,
    ) {
        let id = ask.id().to_owned();
        let (mut review, permissions) = match self.plugin_page.verified_review(&ask, &fetched) {
            Ok(review) => review,
            Err(error) => {
                self.plugins_fetch_failed(Some(&ask), url, FetchError::Mismatch(error));
                return;
            }
        };
        if matches!(ask, Ask::Bulk { .. }) {
            self.plugins_install_fetched(fetched, &id, effects);
            return;
        }
        let installed = self
            .plugins_page()
            .installed
            .into_iter()
            .find(|installed| installed.id == id);
        if let Some(installed) = &installed {
            review.replaces = Some(installed.version.clone());
            let adds_access = self
                .state
                .plugins
                .as_ref()
                .and_then(|plugins| plugins.permissions(&fetched.id))
                .is_none_or(|old| {
                    icebreak_app_state::plugins::powerful::expands(&old, &permissions)
                });
            // A host is reach as much as a capability is: a new one in
            // the manifest would be granted by the one click, and with
            // `messages.read` it is where messages could go. So is more
            // memory than the person agreed to.
            let adds_host = review.network.iter().any(|host| {
                !installed
                    .grants
                    .iter()
                    .any(|grant| &grant.host == host && (grant.declared || grant.allowed))
            });
            let adds_memory = review.memory_pages > installed.memory_pages;
            let adds =
                adds_access || adds_host || adds_memory || (review.blocks && !installed.blocks);
            // An update that asks for nothing the person hasn't already
            // given is one click (`docs/plugins/host.md`); one that
            // does shows its review first.
            if ask.is_update() && !adds {
                self.plugin_page
                    .progress
                    .insert(id.clone(), Progress::Installing);
                let installed_now = self.plugins_install_fetched(fetched, &id, effects);
                // Update all goes on to the next, if this one went in.
                if installed_now {
                    self.plugins_update_next();
                } else {
                    self.plugin_page.updating.clear();
                }
                return;
            }
        }
        // Advanced's switch: one that asks for nothing risky goes in on the
        // click. An update never does (what it adds is for the person to see),
        // and a repository's own address isn't reviewed by anyone.
        if self.plugin_page.skip_review
            && installed.is_none()
            && matches!(ask, Ask::Install { .. })
            && !review.risky()
        {
            self.plugins_install_fetched(fetched, &id, effects);
            return;
        }
        self.stop_updating_all(&review.name);
        self.plugin_page.progress.insert(id, Progress::Waiting);
        self.plugins_review_ready(fetched, review);
    }

    fn plugins_review_ready(&mut self, fetched: installing::Fetched, review: page::Review) {
        self.plugin_page.ready.push_back(Ready { fetched, review });
        self.plugins_promote_review();
    }

    fn plugins_promote_review(&mut self) {
        if !matches!(self.plugin_page.find, Find::Idle | Find::Failed { .. }) {
            return;
        }
        if let Some(next) = self.plugin_page.ready.pop_front() {
            self.plugin_page.find = Find::Review(Box::new(next.review));
            self.plugin_page.fetched = Some(next.fetched);
        }
    }

    fn plugins_install_fetched(
        &mut self,
        fetched: installing::Fetched,
        id: &str,
        effects: &mut Vec<AppEffect>,
    ) -> bool {
        self.plugin_page
            .progress
            .insert(id.to_owned(), Progress::Installing);
        if let Some(run) = self.plugin_page.bulk.as_mut() {
            run.state(id, BulkState::Installing);
        }
        // A plugin new to this computer, as an update replaces one already here.
        let new_here = !self
            .plugins_page()
            .installed
            .iter()
            .any(|installed| installed.id == id);
        let Some(plugins) = self.state.plugins.as_mut() else {
            let why = self.plugins_unavailable("it can't be installed");
            self.plugin_page
                .progress
                .insert(id.to_owned(), Progress::Failed(why.clone()));
            if let Some(run) = self.plugin_page.bulk.as_mut() {
                run.state(id, BulkState::Failed(why));
            }
            return false;
        };
        match plugins.install(&fetched.into_package()) {
            Ok(()) => {
                self.plugin_page
                    .progress
                    .insert(id.to_owned(), Progress::Installed);
                let turn_on = match self.plugin_page.bulk.as_mut() {
                    Some(run) if run.rows.iter().any(|row| row.id == id) => {
                        run.state(id, BulkState::Installed);
                        run.turn_on
                    }
                    _ => self.plugin_page.turn_on_installed && new_here,
                };
                if turn_on && let Ok(plugin) = PluginId::parse(id) {
                    effects.extend(self.dispatch(AppAction::Plugin(PluginAction::SetEnabled {
                        plugin,
                        enabled: true,
                    })));
                }
                effects.extend(self.plugins_interface_moved());
                true
            }
            Err(error) => {
                let why = format!("{error:#}");
                self.plugin_page
                    .progress
                    .insert(id.to_owned(), Progress::Failed(why.clone()));
                if let Some(run) = self.plugin_page.bulk.as_mut() {
                    run.state(id, BulkState::Failed(why));
                }
                false
            }
        }
    }

    fn plugins_update_all(&mut self) -> Vec<AppEffect> {
        self.plugins_update_these(None)
    }

    fn plugins_update_these(&mut self, only: Option<&[String]>) -> Vec<AppEffect> {
        self.plugin_page.updating = self
            .plugins_page()
            .installed
            .into_iter()
            .filter(|installed| only.is_none_or(|only| only.contains(&installed.id)))
            .filter(|installed| {
                installed
                    .update
                    .as_ref()
                    .is_some_and(|update| update.adds.is_empty())
            })
            .map(|installed| installed.id)
            .collect();
        self.plugin_page.updating.reverse();
        self.plugins_update_next();
        vec![AppEffect::Plugin(crate::Effect::Page)]
    }

    fn plugins_update_next(&mut self) {
        while let Some(next) = self.plugin_page.updating.pop() {
            let _ = self.plugins_update(&next);
            // A plugin that couldn't start (nothing to update from) is
            // passed over; one that did is on its way.
            if matches!(
                self.plugin_page.progress.get(&next),
                Some(Progress::Fetching)
            ) {
                return;
            }
        }
    }

    fn stop_updating_all(&mut self, name: &str) {
        let left = std::mem::take(&mut self.plugin_page.updating);
        if left.is_empty() {
            return;
        }
        self.state.notice = Some(format!(
            "{name} asks for more than it had, so Update all stopped there. {} more can be \
             updated from their rows.",
            left.len()
        ));
    }

    fn plugins_catalog_refresh(&mut self) -> bool {
        if self.plugin_page.refreshing {
            return true;
        }
        let Some(plugins) = self.state.plugins.as_mut() else {
            return false;
        };
        self.plugin_page.refreshing = true;
        plugins.catalog(marketplace::registry(), true);
        true
    }

    fn plugins_update_fresh(&mut self, then: Then) -> Vec<AppEffect> {
        let stale = self.plugin_page.open
            && self.plugin_page.registry.is_some()
            && self
                .plugin_page
                .read_at
                .is_some_and(|at| at.elapsed() > CATALOG_FRESH);
        if stale && self.plugins_catalog_refresh() {
            // The row says so while the registry is read.
            if let Then::One(plugin) = &then {
                self.plugin_page
                    .progress
                    .insert(plugin.clone(), Progress::Fetching);
            }
            self.plugin_page.after_refresh.push(then);
            return vec![AppEffect::Plugin(crate::Effect::Page)];
        }
        self.plugins_update_then(then)
    }

    fn plugins_update_then(&mut self, then: Then) -> Vec<AppEffect> {
        match then {
            Then::One(plugin) => self.plugins_update(&plugin),
            Then::All => self.plugins_update_all(),
            Then::Many(plugins) => self.plugins_update_these(Some(&plugins)),
        }
    }

    fn plugins_catalog_ask(&mut self, forced: bool) -> Vec<AppEffect> {
        let loaded = matches!(self.plugin_page.catalog, Catalog::Ready(_));
        let busy = matches!(self.plugin_page.catalog, Catalog::Loading);
        if busy || loaded || (!forced && self.plugin_page.asked) {
            return Vec::new();
        }
        self.plugin_page.asked = true;
        match self.state.plugins.as_mut() {
            Some(plugins) => {
                self.plugin_page.catalog = Catalog::Loading;
                plugins.catalog(marketplace::registry(), forced);
            }
            None => {
                self.plugin_page.catalog =
                    Catalog::Failed(self.plugins_unavailable("there's no marketplace to browse"));
            }
        }
        vec![AppEffect::Plugin(crate::Effect::Page)]
    }

    fn plugins_catalog_open(&mut self) -> Vec<AppEffect> {
        self.plugin_page.open = true;
        self.plugins_catalog_ask(false)
    }

    fn plugins_catalog_close(&mut self) -> Vec<AppEffect> {
        let held = !matches!(self.plugin_page.catalog, Catalog::Unloaded)
            || self.plugin_page.registry.is_some();
        self.plugin_page.catalog = Catalog::Unloaded;
        self.plugin_page.registry = None;
        // Keep outstanding asks so replies still require their marketplace
        // listing and cannot be mistaken for a manual URL install.
        self.plugin_page.ready.clear();
        self.plugin_page.progress.clear();
        self.plugin_page.bulk = None;
        self.plugin_page.updating.clear();
        self.plugin_page.asked = false;
        self.plugin_page.open = false;
        // What was read from other clients goes with the page, unless plugins
        // are still being brought over.
        if self.plugin_page.bring.current.is_none() && self.plugin_page.bring.queue.is_empty() {
            self.plugin_page.bring = BringState::default();
        }
        self.plugin_page.read_at = None;
        self.plugin_page.refreshing = false;
        self.plugin_page.after_refresh.clear();
        let forgot = self.forget_plugin_icons();
        if held || forgot {
            vec![AppEffect::Plugin(crate::Effect::Page)]
        } else {
            Vec::new()
        }
    }

    fn forget_plugin_icons(&mut self) -> bool {
        let icons: Vec<String> = {
            let state = &self.state;
            state
                .pictures
                .keys()
                .filter(|url| marketplace::icon_id(url).is_some())
                .cloned()
                .collect()
        };
        for url in &icons {
            self.state.pictures.remove(url);
        }
        if !icons.is_empty() {
            self.state.picture_changes += 1;
        }
        !icons.is_empty()
    }

    fn plugins_install_listed(&mut self, plugin: &str) -> Vec<AppEffect> {
        let Some(entry) = self
            .plugin_page
            .registry
            .as_deref()
            .and_then(|registry| registry.entry(plugin))
            .cloned()
        else {
            self.state.notice = Some(format!(
                "The marketplace doesn't list {plugin}. Reload the page to read it again."
            ));
            return Vec::new();
        };
        self.plugins_find(entry.url(), Some(Ask::Install { id: entry.id }));
        vec![AppEffect::Plugin(crate::Effect::Page)]
    }

    fn plugins_update(&mut self, plugin: &str) -> Vec<AppEffect> {
        let installed = self
            .plugins_page()
            .installed
            .into_iter()
            .find(|installed| installed.id == plugin);
        // The registry's entry is the pin to go to for a plugin that came
        // from the marketplace, or from the repository the entry names. One
        // the person installed from a URL of their own (a fork, a branch) is
        // updated from there: an entry that happens to share its id, listed
        // after the install, doesn't take its place.
        let asked = self
            .plugin_page
            .registry
            .as_deref()
            .and_then(|registry| registry.entry(plugin))
            .filter(|entry| {
                installed
                    .as_ref()
                    .is_none_or(|installed| entry.tracks(installed))
            })
            .map(|entry| entry.url());
        let listed = asked.is_some();
        let url = match asked {
            Some(url) => url,
            None => {
                let Some(installed) = installed else {
                    return Vec::new();
                };
                if installed.source.is_empty() {
                    self.state.notice = Some(format!(
                        "{} comes from a folder, and reloads when its files change, so there is \
                         nothing to update from.",
                        installed.name
                    ));
                    return Vec::new();
                }
                let mut url = installed.source.clone();
                let named = !matches!(installed.reference.as_str(), "" | "HEAD");
                if named {
                    url.push_str("#ref=");
                    url.push_str(&installed.reference);
                }
                if !installed.path.is_empty() {
                    url.push_str(if named { "&path=" } else { "#path=" });
                    url.push_str(&installed.path);
                }
                url
            }
        };
        self.plugins_find(
            url,
            Some(Ask::Update {
                id: plugin.to_owned(),
                listed,
            }),
        );
        vec![AppEffect::Plugin(crate::Effect::Page)]
    }

    fn plugins_unavailable(&self, then: &str) -> String {
        if icebreak_app_state::plugins::safe_mode() {
            format!("Plugins are off in this run (--no-plugins), so {then}.")
        } else {
            format!("The plugin system isn't running, so {then}.")
        }
    }

    fn plugins_install(&mut self) -> Vec<AppEffect> {
        let Some(fetched) = self.plugin_page.fetched.take() else {
            return Vec::new();
        };
        let id = fetched.id.to_string();
        let source = fetched.source.clone();
        // Turns on afterwards only when Advanced's switch says so: otherwise
        // its row offers the switch.
        let mut effects = Vec::new();
        if self.plugins_install_fetched(fetched, &id, &mut effects) {
            self.plugin_page.find = Find::Idle;
            self.plugin_page.fetched = None;
            return effects;
        }
        let why = match self.plugin_page.progress.get(&id) {
            Some(Progress::Failed(why)) => why.clone(),
            _ => "it couldn't be written".to_owned(),
        };
        self.plugin_page.find = Find::Failed {
            url: source,
            error: FetchError::Unreachable(why),
        };
        effects
    }

    fn plugins_bulk_start(&mut self, plugins: &[String], turn_on: bool) -> Vec<AppEffect> {
        if self
            .plugin_page
            .bulk
            .as_ref()
            .is_some_and(|run| !run.rows.iter().all(|row| bulk_done(&row.state)))
        {
            return Vec::new();
        }
        let installed: Vec<String> = self
            .plugins_page()
            .installed
            .into_iter()
            .map(|installed| installed.id)
            .collect();
        let mut run = BulkRun {
            reviewed: self.plugin_page.reviewed_catalog(),
            rows: Vec::new(),
            queue: std::collections::VecDeque::new(),
            turn_on,
        };
        for id in plugins {
            if run.rows.iter().any(|row| row.id == *id) {
                continue;
            }
            let entry = self
                .plugin_page
                .registry
                .as_deref()
                .and_then(|registry| registry.entry(id));
            let name = entry.map_or_else(|| id.clone(), |entry| entry.name.clone());
            let state = if installed.contains(id) {
                BulkState::Skipped("already installed".into())
            } else if entry.is_none() {
                BulkState::Failed("the marketplace doesn't list it any more".into())
            } else {
                run.queue.push_back(id.clone());
                BulkState::Waiting
            };
            run.rows.push(BulkRow {
                id: id.clone(),
                name,
                state,
            });
        }
        self.plugin_page.bulk = Some(run);
        self.plugins_bulk_next();
        vec![AppEffect::Plugin(crate::Effect::Page)]
    }

    fn plugins_bulk_next(&mut self) {
        loop {
            let Some(run) = self.plugin_page.bulk.as_mut() else {
                return;
            };
            if run
                .rows
                .iter()
                .any(|row| matches!(row.state, BulkState::Fetching | BulkState::Installing))
            {
                return;
            }
            let Some(id) = run.queue.pop_front() else {
                return;
            };
            run.state(&id, BulkState::Fetching);
            let url = self
                .plugin_page
                .registry
                .as_deref()
                .and_then(|registry| registry.entry(&id))
                .map(marketplace::Entry::url);
            let Some(url) = url else {
                if let Some(run) = self.plugin_page.bulk.as_mut() {
                    run.state(&id, BulkState::Failed("the marketplace was closed".into()));
                }
                continue;
            };
            self.plugin_page.progress.remove(&id);
            self.plugins_find(url, Some(Ask::Bulk { id: id.clone() }));
            // One that couldn't even start has its reason already.
            if let Some(Progress::Failed(why)) = self.plugin_page.progress.get(&id).cloned()
                && let Some(run) = self.plugin_page.bulk.as_mut()
            {
                run.state(&id, BulkState::Failed(why));
                continue;
            }
            return;
        }
    }

    fn plugins_bulk_end(&mut self) -> Vec<AppEffect> {
        let Some(run) = self.plugin_page.bulk.as_mut() else {
            return Vec::new();
        };
        for row in &mut run.rows {
            if row.state == BulkState::Waiting {
                row.state = BulkState::Skipped("stopped before it started".into());
            }
        }
        run.queue.clear();
        if run.rows.iter().all(|row| bulk_done(&row.state)) {
            self.plugin_page.bulk = None;
        }
        vec![AppEffect::Plugin(crate::Effect::Page)]
    }

    fn plugins_install_file(&mut self, path: &std::path::Path) -> Vec<AppEffect> {
        let fetched = match installing::from_file(path) {
            Ok(fetched) => fetched,
            Err(error) => {
                self.state.notice = Some(error);
                return Vec::new();
            }
        };
        let name = fetched.review().name;
        let Some(plugins) = self.state.plugins.as_mut() else {
            self.state.notice = Some(self.plugins_unavailable("nothing can be installed"));
            return Vec::new();
        };
        match plugins.install(&fetched.into_package()) {
            // The row it becomes offers the switch, so nothing has to say so.
            Ok(()) => vec![AppEffect::Plugin(crate::Effect::Page)],
            Err(error) => {
                self.state.notice = Some(format!("Couldn't install {name}: {error:#}"));
                Vec::new()
            }
        }
    }

    fn plugins_load_folder(&mut self, folder: &std::path::Path) -> Vec<AppEffect> {
        let Some(plugins) = self.state.plugins.as_mut() else {
            self.state.notice = Some(self.plugins_unavailable("no folder can be loaded"));
            return Vec::new();
        };
        match plugins.load_folder(folder) {
            Ok(plugin) => {
                self.state.notice = Some(format!(
                    "{plugin} is loaded from {} and reloads when it changes.",
                    folder.display()
                ));
                vec![AppEffect::Plugin(crate::Effect::Page)]
            }
            Err(error) => {
                self.state.notice = Some(format!("Couldn't load {}: {error:#}", folder.display()));
                Vec::new()
            }
        }
    }

    fn plugins_remove(&mut self, plugin: &str, delete_data: bool) -> Vec<AppEffect> {
        let parsed = match PluginId::parse(plugin) {
            Ok(id) => id,
            Err(error) => {
                self.state.notice = Some(format!("Couldn't remove {plugin}: {error}"));
                return Vec::new();
            }
        };
        let Some(plugins) = self.state.plugins.as_mut() else {
            return Vec::new();
        };
        match plugins.uninstall(&parsed, delete_data) {
            Ok(()) => vec![AppEffect::Plugin(crate::Effect::Page)],
            Err(error) => {
                self.state.notice = Some(format!("Couldn't remove {plugin}: {error}"));
                Vec::new()
            }
        }
    }

    fn plugins_roll_back(&mut self, plugin: &str) -> Vec<AppEffect> {
        let Some(plugins) = self.state.plugins.as_mut() else {
            return Vec::new();
        };
        let parsed = match PluginId::parse(plugin) {
            Ok(id) => id,
            Err(error) => {
                self.state.notice = Some(format!("Couldn't roll {plugin} back: {error}"));
                return Vec::new();
            }
        };
        match plugins.roll_back(&parsed) {
            Ok(()) => vec![AppEffect::Plugin(crate::Effect::Page)],
            Err(error) => {
                self.state.notice = Some(format!("Couldn't roll {plugin} back: {error}"));
                Vec::new()
            }
        }
    }
}
