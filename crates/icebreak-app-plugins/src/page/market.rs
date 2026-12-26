//! The page's limits and settings, the catalog and installing.

use super::*;

#[doc(hidden)]
pub trait PluginsPageMarket {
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
    fn plugins_set_setting(&mut self, plugin: &str, edit: icebreak_plugins_ui::settings::Edit);
    /// Hands a widget's input to the plugin that drew it.
    fn plugins_setting_widget(&mut self, plugin: &str, key: &str, id: &str, value: &str);
    /// A fetch the marketplace asked for failed: its row says why, and the
    /// page shows the reason where the person is looking. A selection's goes
    /// on to its next plugin and keeps the reason for its summary.
    fn plugins_fetch_failed(&mut self, ask: Option<&Ask>, url: String, error: FetchError);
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
    /// Reads the registry again in the background. Whether it was asked: it is
    /// not when there is no plugin system, and it is already when one is
    /// being read.
    fn plugins_catalog_refresh(&mut self) -> bool;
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
    /// Why nothing can be installed, or a folder loaded, when the plugin
    /// system isn't open. A run started with `--no-plugins` is the person's own
    /// choice, so it says so rather than blaming a system that didn't fail.
    fn plugins_unavailable(&self, then: &str) -> String;
    /// Writes what the review showed into the store, which is what Install
    /// means. The page then lists it, and nothing is running until it is
    /// enabled.
    fn plugins_install(&mut self) -> Vec<AppEffect>;
    /// Writes a `.js` file the person picked into the store.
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
impl PluginsPageMarket for Application {
    fn plugins_set_limits(
        &mut self,
        change: impl FnOnce(icebreak_plugin_api::limits::Limits) -> icebreak_plugin_api::limits::Limits,
    ) -> Vec<AppEffect> {
        let Some(plugins) = self.state.plugins.as_mut() else {
            return Vec::new();
        };
        let chosen = change(plugins.limits());
        if let Err(error) = plugins.set_limits(chosen) {
            self.state.show_error(format!(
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
                    self.state
                        .show_error(format!("Couldn't take {name} back: {error:#}"));
                }
                return vec![AppEffect::Plugin(crate::Effect::Page)];
            }
        };
        let (Ok(id), Ok(pattern)) = (PluginId::parse(plugin), HostPattern::parse(host)) else {
            self.state
                .show_error(format!("Couldn't take {host} back from {plugin}"));
            return Vec::new();
        };
        if let Some(plugins) = self.state.plugins.as_ref()
            && let Err(error) = plugins.revoke_host(&id, &pattern)
        {
            self.state
                .show_error(format!("Couldn't take {host} back: {error:#}"));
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

    fn plugins_set_setting(&mut self, plugin: &str, edit: icebreak_plugins_ui::settings::Edit) {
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
            self.state.show_error(format!(
                "The marketplace doesn't list {plugin}. Reload the page to read it again."
            ));
            return Vec::new();
        };
        self.plugins_find(entry.url(), Some(Ask::Install { id: entry.id }));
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

    fn plugins_install_file(&mut self, path: &std::path::Path) -> Vec<AppEffect> {
        let fetched = match installing::from_file(path) {
            Ok(fetched) => fetched,
            Err(error) => {
                self.state.show_error(error);
                return Vec::new();
            }
        };
        let name = fetched.review().name;
        let Some(plugins) = self.state.plugins.as_mut() else {
            self.state
                .show_error(self.plugins_unavailable("nothing can be installed"));
            return Vec::new();
        };
        match plugins.install(&fetched.into_package()) {
            // The row it becomes offers the switch, so nothing has to say so.
            Ok(()) => vec![AppEffect::Plugin(crate::Effect::Page)],
            Err(error) => {
                self.state
                    .show_error(format!("Couldn't install {name}: {error:#}"));
                Vec::new()
            }
        }
    }

    fn plugins_load_folder(&mut self, folder: &std::path::Path) -> Vec<AppEffect> {
        let Some(plugins) = self.state.plugins.as_mut() else {
            self.state
                .show_error(self.plugins_unavailable("no folder can be loaded"));
            return Vec::new();
        };
        match plugins.load_folder(folder) {
            Ok(plugin) => {
                self.state.show_news(format!(
                    "{plugin} is loaded from {} and reloads when it changes.",
                    folder.display()
                ));
                vec![AppEffect::Plugin(crate::Effect::Page)]
            }
            Err(error) => {
                self.state
                    .show_error(format!("Couldn't load {}: {error:#}", folder.display()));
                Vec::new()
            }
        }
    }

    fn plugins_remove(&mut self, plugin: &str, delete_data: bool) -> Vec<AppEffect> {
        let parsed = match PluginId::parse(plugin) {
            Ok(id) => id,
            Err(error) => {
                self.state
                    .show_error(format!("Couldn't remove {plugin}: {error}"));
                return Vec::new();
            }
        };
        let Some(plugins) = self.state.plugins.as_mut() else {
            return Vec::new();
        };
        match plugins.uninstall(&parsed, delete_data) {
            Ok(()) => vec![AppEffect::Plugin(crate::Effect::Page)],
            Err(error) => {
                self.state
                    .show_error(format!("Couldn't remove {plugin}: {error}"));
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
                self.state
                    .show_error(format!("Couldn't roll {plugin} back: {error}"));
                return Vec::new();
            }
        };
        match plugins.roll_back(&parsed) {
            Ok(()) => vec![AppEffect::Plugin(crate::Effect::Page)],
            Err(error) => {
                self.state
                    .show_error(format!("Couldn't roll {plugin} back: {error}"));
                Vec::new()
            }
        }
    }
}
