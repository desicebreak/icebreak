//! Plugin UI integration for the Rune window (`icebreak-core/plugins`).
//!
//! Covers safe-mode crash dialog, host consent / powerful capability / sign-in
//! / link-confirmation dialogs, floating toast cards, status/recording/rate
//! indicators, web-named key forwarding, and the declarative `Tree` renderer.

#[cfg(feature = "plugins")]
pub(crate) mod column;
#[cfg(feature = "plugins")]
pub(crate) mod files;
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
use icebreak_core::application::prelude::*;
use std::collections::{BTreeMap, HashSet};

#[cfg(feature = "plugins")]
use icebreak_core::{
    application::{Action, plugins::Action as PluginAction},
    plugins::page::{Request, View as PluginPageView},
};
#[cfg(feature = "plugins")]
use rune::{El, TextEdit};

use crate::window::Window;

/// Window-local state for the plugin UI.
#[derive(Default)]
pub(crate) struct PluginsUi {
    #[cfg_attr(
        not(feature = "plugins"),
        allow(dead_code, reason = "a build without plugins changes nothing")
    )]
    pub look: look::Look,
    #[cfg(feature = "plugins")]
    pub crash_later: bool,
    #[cfg(feature = "plugins")]
    pub consent_remember: bool,
    #[cfg(feature = "plugins")]
    pub sign_in_input: TextEdit,
    #[cfg(feature = "plugins")]
    pub sign_in_plugin: Option<String>,
    #[cfg(feature = "plugins")]
    pub confirm_open: Option<(String, String)>,
    #[cfg(feature = "plugins")]
    pub dismissed_toasts: HashSet<String>,
    #[cfg(feature = "plugins")]
    pub toasts_expanded: bool,
    #[cfg(feature = "plugins")]
    pub strip: tabs::Strip,
    #[cfg(feature = "plugins")]
    pub column: column::Column,
    #[cfg(feature = "plugins")]
    pub folds: fold::Folds,
    #[cfg(feature = "plugins")]
    pub rows: row_drag::Rows,
    #[cfg(feature = "plugins")]
    pub tabs: BTreeMap<String, usize>,
    #[cfg(feature = "plugins")]
    pub collapsed: BTreeMap<String, bool>,
    #[cfg(feature = "plugins")]
    pub page: Option<PluginPageView>,
    #[cfg(feature = "plugins")]
    pub selected: Option<String>,
    #[cfg(feature = "plugins")]
    pub search: TextEdit,
    #[cfg(feature = "plugins")]
    pub inputs: BTreeMap<String, TextEdit>,
    #[cfg(feature = "plugins")]
    pub empty_input: TextEdit,
    #[cfg(feature = "plugins")]
    pub delete_confirm: Option<String>,
}

#[cfg(feature = "plugins")]
impl Window {
    pub(crate) fn sync_plugins(&mut self, tx: &mut rune::Tx) {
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

    pub(crate) fn open_plugin_page(&mut self) {
        self.client.plugins_page_request(Request::Open);
        self.refresh_plugin_page();
    }

    pub(crate) fn refresh_plugin_page(&mut self) {
        let _ = self.client.take_plugin_page_dirty();
        self.plugins_ui.page = Some(self.client.app.plugins_page());
    }

    pub(crate) fn plugin_request(&mut self, request: Request) {
        self.client.plugins_page_request(request);
        self.refresh_plugin_page();
        self.follow();
    }

    pub(crate) fn pick_plugin_file(&mut self) {
        self.ask(crate::dialogs::Ask::PluginFile);
    }

    pub(crate) fn plugin_saved(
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

    pub(crate) fn plugin_opened(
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

    pub(crate) fn plugin_file(&mut self, path: std::path::PathBuf) {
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

    pub(crate) fn plugin_escape(&mut self) -> bool {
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

    pub(crate) fn plugin_has_overlay(&self) -> bool {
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

    pub(crate) fn plugin_overlays(&self, mut root: El) -> El {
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
impl Window {
    pub(crate) fn sync_plugins(&mut self, _: &mut rune::Tx) {}
    pub(crate) fn plugin_escape(&mut self) -> bool {
        false
    }
    pub(crate) fn plugin_has_overlay(&self) -> bool {
        false
    }
    pub(crate) fn plugin_overlays(&self, root: rune::El) -> rune::El {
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
