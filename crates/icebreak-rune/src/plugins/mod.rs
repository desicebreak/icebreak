//! Plugin UI integration for the Rune window (`icebreak-core/plugins`).
//!
//! Covers safe-mode crash dialog, host consent / powerful capability / sign-in
//! / link-confirmation dialogs, floating toast cards, status/recording/rate
//! indicators, web-named key forwarding, and the declarative `Tree` renderer.

#[cfg(feature = "plugins")]
use crate::plugins::look::on::WindowPluginsLookOn;
#[cfg(feature = "plugins")]
use crate::view::settings::WindowSettings;
#[cfg(feature = "plugins")]
pub(crate) mod column;
#[cfg(feature = "plugins")]
pub(crate) mod fold;
#[cfg(feature = "plugins")]
pub(crate) mod keys;
#[cfg(feature = "plugins")]
pub(crate) mod kit_icons;
pub(crate) mod look;
#[cfg(feature = "plugins")]
pub(crate) mod overlay;
#[cfg(feature = "plugins")]
pub(crate) mod row_drag;
#[cfg(feature = "plugins")]
pub(crate) mod safe_mode;
#[cfg(feature = "plugins")]
mod sliver;
#[cfg(feature = "plugins")]
pub(crate) mod slots;
#[cfg(feature = "plugins")]
pub(crate) mod tabs;
#[cfg(feature = "plugins")]
pub(crate) mod toasts;
#[cfg(feature = "plugins")]
pub(crate) mod tree;

#[cfg(feature = "plugins")]
use icebreak_core::{
    application::{Action, plugins::Action as PluginAction},
    plugins::page::Request,
};
#[cfg(feature = "plugins")]
use rune::{El, TextEdit};

use crate::window::Window;

#[cfg(feature = "plugins")]
pub(crate) trait WindowPlugins {
    fn sync_plugins(&mut self, tx: &mut rune::Tx);
    fn open_plugin_page(&mut self);
    fn refresh_plugin_page(&mut self);
    fn plugin_request(&mut self, request: Request);
    fn pick_plugin_file(&mut self);
    fn plugin_saved(
        &mut self,
        plugin: icebreak_plugin_api::PluginId,
        call: u64,
        saved: Result<Option<String>, String>,
    );
    fn plugin_opened(
        &mut self,
        plugin: icebreak_plugin_api::PluginId,
        call: u64,
        opened: Result<Option<icebreak_core::application::plugins::OpenedFile>, String>,
    );
    fn plugin_file(&mut self, path: std::path::PathBuf);
    fn open_settings_section_by_name(&mut self, name: &str);
    fn plugin_escape(&mut self) -> bool;
    fn plugin_has_overlay(&self) -> bool;
    fn plugin_overlays(&self, root: El) -> El;
}

#[cfg(feature = "plugins")]
impl WindowPlugins for Window {
    fn sync_plugins(&mut self, tx: &mut rune::Tx) {
        if self.client.take_plugin_interface() {
            self.refresh_plugins();
        }
        let sign_in_id = self
            .client
            .state()
            .plugin_sign_in
            .as_ref()
            .map(|ask| ask.plugin.as_str().to_owned());
        if self.plugins_ui.sign_in_plugin != sign_in_id {
            self.plugins_ui.sign_in_plugin = sign_in_id;
            self.plugins_ui.sign_in_input = TextEdit::new("");
        }
        for text in self.client.take_plugin_copy_texts() {
            tx.copy(&text);
        }
        if let Some((url, plugin)) = self.client.take_plugin_confirm_open() {
            self.plugins_ui.confirm_open = Some((url, plugin));
        }
        if let Some(section) = self.client.take_plugin_open_settings() {
            self.open_settings_section_by_name(&section);
        }
        if let Some(change) = self.client.take_plugin_voice_settings() {
            if let Some(vol) = change.input_volume {
                self.prefs.set_input_volume(vol);
            }
            if let Some(vol) = change.output_volume {
                self.prefs.set_output_volume(vol);
            }
            if let Some(sup) = change.suppressor {
                self.prefs.set_noise_suppression(sup);
            }
        }
        for ask in self.client.take_plugin_saves() {
            self.ask(crate::dialogs::Ask::PluginSave(ask));
        }
        for ask in self.client.take_plugin_opens() {
            self.ask(crate::dialogs::Ask::PluginOpen(ask));
        }
        if self.client.take_plugin_page_dirty() && self.settings.open {
            self.refresh_plugin_page();
        }
    }

    fn open_plugin_page(&mut self) {
        self.client.plugins_page_request(Request::Open);
        self.refresh_plugin_page();
    }

    fn refresh_plugin_page(&mut self) {
        let _ = self.client.take_plugin_page_dirty();
        self.plugins_ui.page = Some(self.client.app.plugins_page());
    }

    fn plugin_request(&mut self, request: Request) {
        self.client.plugins_page_request(request);
        self.refresh_plugin_page();
        self.follow();
    }

    fn pick_plugin_file(&mut self) {
        self.ask(crate::dialogs::Ask::PluginFile);
    }

    fn plugin_saved(
        &mut self,
        plugin: icebreak_plugin_api::PluginId,
        call: u64,
        saved: Result<Option<String>, String>,
    ) {
        self.dispatch(Action::Plugin(PluginAction::Saved {
            plugin,
            call,
            saved,
        }));
    }

    fn plugin_opened(
        &mut self,
        plugin: icebreak_plugin_api::PluginId,
        call: u64,
        opened: Result<Option<icebreak_core::application::plugins::OpenedFile>, String>,
    ) {
        self.dispatch(Action::Plugin(PluginAction::Opened {
            plugin,
            call,
            opened,
        }));
    }

    fn plugin_file(&mut self, path: std::path::PathBuf) {
        self.plugin_request(Request::InstallFile(path));
    }

    fn open_settings_section_by_name(&mut self, name: &str) {
        use crate::view::settings::Section;
        let section = match name {
            "account" => Section::Account,
            "voice" => Section::Voice,
            "sounds" => Section::Sounds,
            "streamer" | "streamer_mode" => Section::StreamerMode,
            "appearance" => Section::Appearance,
            "notifications" => Section::Notifications,
            "window" => Section::Window,
            "keybinds" => Section::Keybinds,
            "plugins" => Section::Plugins,
            "advanced" => Section::Advanced,
            "about" => Section::About,
            _ => Section::Plugins,
        };
        self.open_settings_on(section);
    }

    fn plugin_escape(&mut self) -> bool {
        if self.plugins_ui.confirm_open.take().is_some() {
            return true;
        }
        if slots::dismiss_dialog(self) {
            return true;
        }
        let state = self.client.state();
        if let Some(ask) = &state.plugin_sign_in {
            let plugin = ask.plugin.clone();
            self.dispatch(Action::Plugin(PluginAction::SignInClosed(plugin)));
            return true;
        }
        if let Some(ask) = &state.plugin_consent {
            let plugin = ask.plugin.clone();
            let host = ask.host.clone();
            self.dispatch(Action::Plugin(PluginAction::AnswerConsent {
                plugin,
                host,
                allow: false,
                remember: false,
            }));
            return true;
        }
        if let Some(ask) = &state.plugin_powerful {
            let plugin = ask.plugin.clone();
            let capability = ask.capability;
            self.dispatch(Action::Plugin(PluginAction::AnswerPowerful {
                plugin,
                capability,
                allow: false,
                folder: None,
            }));
            return true;
        }
        if state.plugin_crash.is_some() && !self.plugins_ui.crash_later {
            self.plugins_ui.crash_later = true;
            return true;
        }
        false
    }

    fn plugin_has_overlay(&self) -> bool {
        let state = self.client.state();
        self.plugins_ui.confirm_open.is_some()
            || (state.plugin_crash.is_some() && !self.plugins_ui.crash_later)
            || state.plugin_consent.is_some()
            || state.plugin_powerful.is_some()
            || state.plugin_sign_in.is_some()
            || state.plugin_rate_warning.is_some()
            || state.plugin_recording.is_some()
            || state.plugin_agent.is_some()
            || state.plugin_activity.is_some()
            || slots::has_dialog(self)
            || overlay::has_any(self)
            || toasts::has_visible(self)
    }

    fn plugin_overlays(&self, mut root: El) -> El {
        if let Some(bar) = toasts::status_bars(self) {
            root = root.child(bar);
        }
        if let Some(sprites) = overlay::layer(self) {
            root = root.child(sprites);
        }
        if let Some(stack) = toasts::layer(self) {
            root = root.child(stack);
        }
        if let Some(slot_dialog) = slots::dialog(self) {
            root = root.child(slot_dialog);
        }
        if let Some(dialog) = safe_mode::active_dialog(self) {
            root = root.child(dialog);
        }
        root
    }
}

#[cfg(feature = "plugins")]
pub(crate) fn plugin_banner(w: &Window) -> Option<El> {
    slots::banner(w)
}

#[cfg(feature = "plugins")]
pub(crate) fn plugin_composer(w: &Window) -> Option<El> {
    slots::composer(w)
}

#[cfg(feature = "plugins")]
pub(crate) fn plugin_call_actions(w: &Window) -> Option<El> {
    slots::call_actions(w)
}

#[cfg(feature = "plugins")]
pub(crate) fn plugin_voice_panel(w: &Window) -> Option<El> {
    slots::voice_panel(w)
}

#[cfg(feature = "plugins")]
pub(crate) fn plugin_profile_badges(w: &Window, user_id: &str) -> Option<El> {
    slots::profile_badges(w, user_id)
}

#[cfg(feature = "plugins")]
pub(crate) fn plugin_profile_section(w: &Window, user_id: &str) -> Option<El> {
    slots::profile_section(w, user_id)
}

#[cfg(feature = "plugins")]
pub(crate) fn plugin_message(w: &Window, message_id: &str) -> Option<El> {
    slots::message(w, message_id)
}

#[cfg(feature = "plugins")]
pub(crate) fn plugin_sidebar_banner(w: &Window) -> Option<El> {
    slots::sidebar_banner(w)
}

#[cfg(feature = "plugins")]
pub(crate) fn plugin_account_identity(w: &Window) -> Option<El> {
    slots::account_identity(w)
}

#[cfg(not(feature = "plugins"))]
#[expect(
    clippy::needless_pass_by_ref_mut,
    reason = "the stand-ins have the plugin build's signatures"
)]
pub(crate) trait WindowPlugins {
    fn sync_plugins(&mut self, _: &mut rune::Tx);
    fn plugin_escape(&mut self) -> bool;
    fn plugin_has_overlay(&self) -> bool;
    fn plugin_overlays(&self, root: rune::El) -> rune::El;
}

#[cfg(not(feature = "plugins"))]
impl WindowPlugins for Window {
    fn sync_plugins(&mut self, _: &mut rune::Tx) {}

    fn plugin_escape(&mut self) -> bool {
        false
    }

    fn plugin_has_overlay(&self) -> bool {
        false
    }

    fn plugin_overlays(&self, root: rune::El) -> rune::El {
        root
    }
}

#[cfg(not(feature = "plugins"))]
pub(crate) fn plugin_banner(_: &Window) -> Option<rune::El> {
    None
}

#[cfg(not(feature = "plugins"))]
pub(crate) fn plugin_composer(_: &Window) -> Option<rune::El> {
    None
}

#[cfg(not(feature = "plugins"))]
pub(crate) fn plugin_call_actions(_: &Window) -> Option<rune::El> {
    None
}

#[cfg(not(feature = "plugins"))]
pub(crate) fn plugin_voice_panel(_: &Window) -> Option<rune::El> {
    None
}

#[cfg(not(feature = "plugins"))]
pub(crate) fn plugin_profile_badges(_: &Window, _: &str) -> Option<rune::El> {
    None
}

#[cfg(not(feature = "plugins"))]
pub(crate) fn plugin_profile_section(_: &Window, _: &str) -> Option<rune::El> {
    None
}

#[cfg(not(feature = "plugins"))]
pub(crate) fn plugin_message(_: &Window, _: &str) -> Option<rune::El> {
    None
}

#[cfg(not(feature = "plugins"))]
pub(crate) fn plugin_sidebar_banner(_: &Window) -> Option<rune::El> {
    None
}

#[cfg(not(feature = "plugins"))]
pub(crate) fn plugin_account_identity(_: &Window) -> Option<rune::El> {
    None
}
