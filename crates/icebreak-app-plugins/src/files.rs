//! The save and open dialogs a plugin asks the window for.

use super::*;

#[doc(hidden)]
pub trait PluginsFiles {
    /// Asks the window to open a save dialog for a plugin's `files.save`, or
    /// answers why not: one dialog per plugin at a time.
    fn plugins_save_file(
        &mut self,
        plugin: PluginId,
        call: u64,
        name: String,
        bytes: Vec<u8>,
    ) -> Vec<AppEffect>;
    /// Asks the window to open the system's open dialog for a plugin's
    /// `files.open`, or answers why not: one dialog per plugin at a time,
    /// shared with `files.save`'s.
    fn plugins_open_file(
        &mut self,
        plugin: PluginId,
        call: u64,
        open: icebreak_plugin_api::call::OpenFile,
    ) -> Vec<AppEffect>;
}
impl PluginsFiles for Application {
    fn plugins_save_file(
        &mut self,
        plugin: PluginId,
        call: u64,
        name: String,
        bytes: Vec<u8>,
    ) -> Vec<AppEffect> {
        if self.plugin_saves.contains(&plugin) {
            if let Some(plugins) = self.state.plugins.as_mut() {
                plugins.answer_call(
                    &plugin,
                    call,
                    HostReturn::Denied {
                        reason: format!(
                            "{plugin} already has a save dialog open: one at a time, and the \
                             person answers it first"
                        ),
                    },
                );
            }
            return Vec::new();
        }
        let plugin_name = self
            .state
            .plugins
            .as_ref()
            .and_then(|plugins| plugins.name(&plugin))
            .unwrap_or_else(|| plugin.to_string());
        self.plugin_saves.insert(plugin.clone());
        vec![AppEffect::Plugin(Effect::SaveFile(SaveAsk {
            plugin,
            call,
            plugin_name,
            name,
            bytes: bytes.into(),
        }))]
    }

    fn plugins_open_file(
        &mut self,
        plugin: PluginId,
        call: u64,
        open: icebreak_plugin_api::call::OpenFile,
    ) -> Vec<AppEffect> {
        let Some(plugins) = self.state.plugins.as_mut() else {
            return Vec::new();
        };
        if self.plugin_saves.contains(&plugin) {
            plugins.answer_call(
                &plugin,
                call,
                HostReturn::Denied {
                    reason: format!(
                        "{plugin} already has a file dialog open: one at a time, and the \
                         person answers it first"
                    ),
                },
            );
            return Vec::new();
        }
        let plugin_name = plugins.name(&plugin).unwrap_or_else(|| plugin.to_string());
        let hold = plugins
            .open_dir(&plugin)
            .join(uuid::Uuid::new_v4().simple().to_string());
        self.plugin_saves.insert(plugin.clone());
        vec![AppEffect::Plugin(Effect::OpenFile(OpenAsk {
            plugin,
            call,
            plugin_name,
            title: open.title,
            extensions: open.extensions,
            hold,
            max_bytes: icebreak_plugin_api::limits::MAX_OPENED_FILE_BYTES,
        }))]
    }
}
