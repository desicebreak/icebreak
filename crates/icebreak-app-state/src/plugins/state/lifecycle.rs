//! A plugin's life: turning it on, safe mode, installing, and the page that lists them.

use super::*;

impl PluginState {
    /// Turns a plugin on or off: the registry entry, the helper's instances and
    /// the interface all follow, without a restart.
    pub fn set_enabled(&mut self, plugin: &PluginId, enabled: bool) -> anyhow::Result<()> {
        self.bridge.set_enabled(plugin, enabled)?;
        if enabled {
            self.noted(plugin, icebreak_plugins_store::safe_mode::How::TurnedOn);
        }
        self.note_on();
        Ok(())
    }

    /// Starts this run's safe-mode record under `plugins_dir`, with the
    /// plugins on now.
    pub fn begin_session(&mut self, plugins_dir: &Path) {
        self.session = Some(icebreak_plugins_store::safe_mode::Session::begin(
            plugins_dir,
            self.bridge.on_named(),
        ));
    }

    /// This run's safe-mode record, once begun.
    pub fn session(&self) -> Option<&icebreak_plugins_store::safe_mode::Session> {
        self.session.as_ref()
    }

    /// The plugins on now, by id, with their names.
    pub fn on_named(&self) -> std::collections::BTreeMap<String, String> {
        self.bridge.on_named()
    }

    /// The record follows what is on.
    fn note_on(&self) {
        if let Some(session) = &self.session {
            session.set_on(self.bridge.on_named());
        }
    }

    /// The record notes what this run did to a plugin: the evidence a start
    /// after a crash reads.
    fn noted(&self, plugin: &PluginId, how: icebreak_plugins_store::safe_mode::How) {
        if let Some(session) = &self.session {
            let name = self.bridge.name(plugin).unwrap_or_default();
            session.changed(plugin.as_str(), &name, how);
        }
    }

    /// Every plugin's state, for the page that lists them.
    pub fn statuses(&self) -> Vec<(PluginId, PluginStatus)> {
        self.bridge.statuses()
    }

    /// One plugin's name as its manifest writes it, for the dialog that asks
    /// about it: a person answers about a name, not about an id.
    pub fn name(&self, plugin: &PluginId) -> Option<String> {
        self.bridge.name(plugin)
    }

    /// A number that moves when what the interface draws for plugins does; see
    /// [`Self::interfaces`].
    pub fn interface_key(&self) -> u64 {
        self.bridge.interface_key()
    }

    /// The enabled plugins' manifests as the interface reads them, from the
    /// store.
    pub fn interfaces(&self) -> Vec<icebreak_plugins_ui::Manifest> {
        self.bridge.interfaces()
    }

    /// A plugin's settings as `settings.get` reads them, the defaults where
    /// nothing was set: what a manifest's setting tests are tested against.
    pub fn setting_values(&self, plugin: &PluginId) -> Option<Value> {
        self.bridge.form(plugin).map(|form| form.values.to_json())
    }

    /// Every installed plugin's manifest, state and recent log, for the page
    /// that lists them.
    pub fn listed(&self) -> Vec<icebreak_plugins_store::registry::Listed> {
        self.bridge.listed()
    }

    /// The folder a development plugin was loaded from, which Restart loads
    /// again (`Bridge::package_folder`).
    pub fn package_folder(&self, plugin: &str) -> Option<&Path> {
        self.bridge.package_folder(plugin)
    }

    /// One of a plugin's own pictures from the store, as `assets.get` reads
    /// it (`Bridge::picture`).
    pub fn picture(&self, plugin: &str, name: &str) -> Option<Vec<u8>> {
        self.bridge.picture(plugin, name)
    }

    /// Installs a plugin from a folder and watches it, which is the development
    /// loop: a save in that folder reloads it.
    pub fn load_folder(&mut self, folder: &Path) -> anyhow::Result<PluginId> {
        let plugin = self.bridge.load_folder(folder)?;
        self.noted(&plugin, icebreak_plugins_store::safe_mode::How::Loaded);
        self.note_on();
        Ok(plugin)
    }

    /// Reads a plugin out of its repository, for the page: the answer comes back
    /// as [`Notice::Fetched`], so the window never waits.
    pub fn fetch(&mut self, url: String) {
        self.bridge.fetch(url);
    }

    /// Reads the marketplace's registry for the page: the answer comes back as
    /// [`Notice::Catalog`], so the window never waits on it either.
    pub fn catalog(&mut self, url: String, refresh: bool) {
        self.bridge.catalog(url, refresh);
    }

    pub fn matches_module(&self, plugin: &PluginId, sha256: &str) -> bool {
        self.bridge.matches_module(plugin, sha256)
    }

    /// Writes a fetched plugin into the store, once the person accepted its
    /// review, and tells the page what the store holds now.
    pub fn install(
        &mut self,
        package: &icebreak_plugins_store::store::Package,
    ) -> anyhow::Result<()> {
        let update = self.bridge.name(&package.id).is_some();
        self.bridge.install(package)?;
        self.noted(
            &package.id,
            if update {
                icebreak_plugins_store::safe_mode::How::Updated
            } else {
                icebreak_plugins_store::safe_mode::How::Installed
            },
        );
        self.note_on();
        Ok(())
    }

    /// Removes a plugin, and its storage and settings when `delete_data`.
    pub fn uninstall(&mut self, plugin: &PluginId, delete_data: bool) -> anyhow::Result<()> {
        self.bridge.uninstall(plugin, delete_data)?;
        self.note_on();
        Ok(())
    }

    /// Goes back to the version the last install replaced.
    pub fn roll_back(&mut self, plugin: &PluginId) -> anyhow::Result<()> {
        self.bridge.roll_back(plugin)?;
        self.noted(plugin, icebreak_plugins_store::safe_mode::How::RolledBack);
        self.note_on();
        Ok(())
    }

    /// What Settings → Plugins shows: a copy of what the runtime knows, so
    /// the page reads it without touching a lock. What a form refused comes
    /// with it, because a refused value is never stored and the page's copy of
    /// the form is read back from the store.
    pub fn page(&self) -> icebreak_plugins_ui::page::View {
        // A log line's time is the application's clock: its hour format and its
        // time zone are settings this side holds.
        let mut view = self.bridge.page(&self.grants, &|at: u64| {
            icebreak_text::clock::time_with_seconds(at / 1000)
        });
        for installed in &mut view.installed {
            let Ok(id) = PluginId::parse(&installed.id) else {
                continue;
            };
            if let Some(refused) = self.refused.get(&id) {
                installed.settings.refused = refused.clone();
            }
        }
        view
    }

    /// What the helper process is doing, for the page that says so.
    pub fn helper(&self) -> icebreak_plugins::bridge::HelperState {
        self.bridge.helper()
    }

    /// Why the plugin system is off, when it is.
    pub fn off(&self) -> Option<String> {
        self.bridge.off()
    }

    /// Stops the helper, if it is running. Called when the application exits.
    pub fn shutdown(&mut self) {
        self.bridge.shutdown();
    }
}
