//! What a plugin may do and has been asked about: grants, consent, limits and sign-in.

use super::*;

impl PluginState {
    /// What the application knows, for it to publish into: the account, the
    /// lists, the open room's messages and members. The bridge answers a
    /// guest's reads from the same value, which is why it is cheap to publish
    /// into: an `Arc` clone per change, and nothing at all when nothing moved.
    /// Where the files a plugin made are written for the upload that sends
    /// them.
    pub fn attach_dir(&self) -> &Path {
        &self.attach_dir
    }

    /// The keybind actions the enabled plugins offer, for Settings → Keybinds.
    pub fn keybind_actions(&self) -> Vec<bridge::supervisor_account::KeybindAction> {
        self.bridge.keybind_actions()
    }

    /// The enabled plugin that takes a click on a sidebar row (`row_clicks`)
    /// in place of the room opening.
    pub fn row_click_taker(&self, click: &str) -> Option<PluginId> {
        self.bridge.row_click_taker(click)
    }

    /// The enabled plugin that takes rows dragged onto a drop zone
    /// (`row_drags`): `beside`.
    pub fn row_drag_taker(&self, zone: &str) -> Option<PluginId> {
        self.bridge.row_drag_taker(zone)
    }

    /// The sound a plugin plays for one of Icebreak's sound events, and which
    /// plugin, when one replaces it.
    pub fn sound_for(&self, event: &str) -> Option<bridge::supervisor_account::ReplacedSound> {
        self.bridge.sound_for(event)
    }

    /// The events a plugin replaces the sound of, and whether the person
    /// picked their own file for each.
    pub fn replaced_sounds(&self, plugin: &PluginId) -> Vec<(String, bool)> {
        self.bridge.replaced_sounds(plugin)
    }

    /// The person's own file for one of a plugin's replaced sounds, or none.
    pub fn set_picked_sound(
        &self,
        plugin: &PluginId,
        event: &str,
        file: Option<Vec<u8>>,
    ) -> Result<(), String> {
        self.bridge.set_picked_sound(plugin, event, file)
    }

    pub fn world(&self) -> &Arc<crate::plugins::world::World> {
        &self.world
    }

    /// What the person has allowed, for the page that asks and revokes.
    pub fn grants(&self) -> &Arc<icebreak_plugins_store::grants::Grants> {
        &self.grants
    }

    /// Records the answer to a consent ask, so the plugin's next request is
    /// allowed or refused rather than waiting for a dialog nobody saw.
    ///
    /// The requests already waiting on that answer are let go here too: an
    /// allow makes its request again, and a refusal hands the guest the reason.
    pub fn answer_consent(
        &self,
        plugin: &PluginId,
        host: &icebreak_plugin_api::capability::HostPattern,
        allow: bool,
        lasts: icebreak_plugins_store::grants::Lasts,
    ) -> anyhow::Result<()> {
        self.grants.answer(plugin, host, allow, lasts)?;
        let waiting = self.bridge.answer_consent(plugin, host, allow);
        if waiting > 0 {
            tracing::debug!(
                %plugin,
                host = %host,
                waiting,
                "a consent answer let go the requests that were waiting on it"
            );
        }
        Ok(())
    }

    /// Takes a host back from a plugin: the gate refuses its next request for
    /// it, and the requests already waiting about it are refused now.
    /// Whether powerful plugins are allowed, the switch in Advanced.
    pub fn powerful_enabled(&self) -> bool {
        self.bridge.powerful_enabled()
    }

    /// Turns the switch in Advanced on or off.
    pub fn set_powerful_enabled(&mut self, enabled: bool) -> anyhow::Result<()> {
        self.bridge.set_powerful_enabled(enabled)
    }

    /// Asks the plugins that offer to open links on this one's host; the ids
    /// their offers come back under.
    pub fn link_open(&mut self, url: &str) -> Vec<u64> {
        self.bridge.link_open(url)
    }

    /// Asks for the pictures from the web these drawings show that nobody has
    /// asked for yet.
    pub fn want_pictures(&mut self, wanted: &[(String, String)]) {
        for (plugin, url) in wanted {
            if !self.web_pictures.ask(plugin, url) && !self.web_pictures.retry(plugin, url) {
                continue;
            }
            let asked = PluginId::parse(plugin)
                .ok()
                .is_some_and(|id| self.bridge.web_picture(&id, url));
            if !asked {
                self.web_pictures
                    .arrived(plugin, url, WebPictureState::Failed);
            }
        }
    }

    /// Whether an enabled plugin ranks the quick switcher.
    pub fn ranks_switcher(&self) -> bool {
        self.bridge.ranks_switcher()
    }

    /// Asks it about what the switcher found.
    pub fn switcher_rank(&mut self, pending: icebreak_plugin_api::hook::SwitcherPending) -> bool {
        self.bridge.switcher_rank(pending)
    }

    /// The person's answer to a powerful capability's first-use dialog.
    pub fn answer_powerful(
        &mut self,
        plugin: &PluginId,
        capability: icebreak_plugin_api::capability::Capability,
        allow: bool,
        folder: Option<std::path::PathBuf>,
    ) -> anyhow::Result<()> {
        self.bridge
            .answer_powerful(plugin, capability, allow, folder)
    }

    /// What the person pasted into a plugin's sign-in dialog.
    pub fn sign_in_pasted(&self, plugin: &PluginId, text: &str) -> anyhow::Result<()> {
        self.bridge.sign_in_pasted(plugin, text)
    }

    /// The token a `icebreak://plugin-oauth/<plugin>` link brought back.
    pub fn sign_in_link(&self, plugin: &PluginId, query: &str) -> anyhow::Result<()> {
        self.bridge.sign_in_link(plugin, query)
    }

    /// Keeps the copy of a file the person picked for a plugin's
    /// `files.open`, and gives the body number it is read by.
    pub fn keep_opened(&self, plugin: &PluginId, path: std::path::PathBuf, bytes: u64) -> u64 {
        self.bridge.keep_opened(plugin, path, bytes)
    }

    /// Where the copies of files people picked for plugins are held:
    /// `<data>/plugins-open/<plugin>`.
    pub fn open_dir(&self, plugin: &PluginId) -> std::path::PathBuf {
        self.attach_dir
            .with_file_name("plugins-open")
            .join(plugin.as_str())
    }

    /// A plugin's sign-in dialog was closed before it finished.
    pub fn sign_in_closed(&self, plugin: &PluginId) {
        self.bridge.sign_in_closed(plugin);
    }

    /// Takes a powerful capability back from a plugin.
    pub fn revoke_powerful(
        &mut self,
        plugin: &PluginId,
        capability: icebreak_plugin_api::capability::Capability,
    ) -> anyhow::Result<()> {
        self.bridge.revoke_powerful(plugin, capability)
    }

    /// What an installed plugin's manifest declares it may do.
    pub fn permissions(
        &self,
        plugin: &PluginId,
    ) -> Option<icebreak_plugin_api::capability::Permissions> {
        self.bridge.permissions(plugin)
    }

    /// What the person allowed a plugin of the powerful tier.
    pub fn powerful_granted(&self, plugin: &PluginId) -> icebreak_plugins_store::powerful::Granted {
        self.bridge.powerful_granted(plugin)
    }

    /// A plugin's local endpoint, while it serves.
    pub fn endpoint(
        &self,
        plugin: &PluginId,
    ) -> Option<icebreak_plugins::bridge::supervisor_powerful::EndpointView> {
        self.bridge.endpoint(plugin)
    }

    pub fn revoke_host(
        &self,
        plugin: &PluginId,
        host: &icebreak_plugin_api::capability::HostPattern,
    ) -> anyhow::Result<()> {
        self.grants.revoke(plugin, host)?;
        self.bridge.refuse_host(plugin, host);
        Ok(())
    }

    /// What the person allows the helper: its whole memory budget and how long
    /// an instance may sit without a call before it is evicted.
    pub fn limits(&self) -> icebreak_plugin_api::limits::Limits {
        self.bridge.limits()
    }

    /// Applies a new pair of limits, as [`Self::limits`] reports it from now on:
    /// written to `budget.json`, and sent to a helper that is already running.
    ///
    /// The choice applies now even when it couldn't be written down, which is
    /// what the error says: it is the save's, not the change's.
    pub fn set_limits(
        &mut self,
        chosen: icebreak_plugin_api::limits::Limits,
    ) -> anyhow::Result<()> {
        self.bridge.set_limits(chosen)
    }
}
