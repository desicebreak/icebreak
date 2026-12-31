//! Safe mode, from the application's side: what a start makes of a session
//! that didn't close properly, the question it asks about it, and "Turn all
//! plugins off" with its way back (`icebreak_app_state::plugins::safe_mode` keeps the
//! records and the lock file's part).
//!
//! A start reads the newest record a dead session left before anything opens
//! the plugin store. When the evidence names a plugin, the plugins that were
//! on are held off in the lock file until the person answers, so a plugin that
//! takes Icebreak down as it starts can't do it again before the question is
//! read; with no evidence, they start as usual and the question offers them
//! all off. The question stays in the lock file until it's answered, a second
//! crash included. `--no-plugins` reads and changes none of it.

use super::PluginsHelpers;
use super::{Effect, News};
use crate::prelude::*;
use icebreak_app_state::plugins::state::Notice;
use icebreak_app_state::state::plugins::safe::CrashAnswer;
use icebreak_app_state::{Application, Effect as AppEffect};
use icebreak_plugin_api::PluginId;
use icebreak_plugin_api::message::PluginStatus;
use icebreak_plugins_store::safe_mode::{self, AllOff, Crash, Why};
use icebreak_plugins_store::store::Store;
use std::path::Path;

#[doc(hidden)]
pub trait PluginsSafeActions {
    /// Reads what the last session left, once a run, before the plugin store
    /// opens: the question for the person, and the plugins held off until
    /// they answer it when a plugin is named.
    fn plugins_safe_start(&mut self, data_dir: &Path);
    /// Starts this run's record, once the plugin system is open.
    fn plugins_safe_begin(&mut self, data_dir: &Path);
    /// Applies what the plugin system sent, as [`Self::plugins_news`] does,
    /// with the run's record told which plugin's answer the window is
    /// handling, and which plugins the helper reported failing.
    fn plugins_news_watched(&mut self, news: News) -> Vec<AppEffect>;
    /// The person answered the question about the last session.
    fn plugins_crash_answer(&mut self, answer: CrashAnswer) -> Vec<AppEffect>;
    /// Turns every plugin off and remembers which were on, added to what an
    /// earlier press remembered.
    fn plugins_turn_all_off(&mut self) -> Vec<AppEffect>;
    /// Restores what "Turn all plugins off" remembered: exactly those on,
    /// the rest off. One that was uninstalled since stays uninstalled.
    fn plugins_turn_back_on(&mut self) -> Vec<AppEffect>;
    /// What "Turn them back on" would restore, for the page.
    fn plugins_all_off(&self) -> Vec<String>;
}

/// Whether a session that left its record has something to ask about. A phone
/// ends an app in the background whenever it likes, and swiping one away does
/// it too, so there only a hang or a panic on a plugin says it went wrong.
fn asks_about(crash: &Crash) -> bool {
    !cfg!(any(target_os = "android", target_os = "ios"))
        || matches!(crash.why, Some(Why::Hung | Why::Panicked))
}

trait PluginsSafeHelpers {
    fn plugin_on(&self, plugin: &PluginId) -> bool;
    /// Writes the question and the remembered set back to the lock file.
    fn plugins_safe_save(&self);
}

impl PluginsSafeActions for Application {
    fn plugins_safe_start(&mut self, data_dir: &Path) {
        if self.plugin_safe.looked {
            return;
        }
        self.plugin_safe.looked = true;
        self.plugin_safe.dir = Some(data_dir.to_owned());
        let Ok(store) = Store::open(data_dir) else {
            return;
        };
        let mut kept = store.safe_mode();
        if let Some(record) = safe_mode::previous(store.root())
            && let Some(mut crash) = record.blame().filter(asks_about)
        {
            tracing::warn!(
                plugin = crash.plugin.as_deref().unwrap_or("none"),
                why = ?crash.why,
                "the last session didn't close properly"
            );
            if crash.plugin.is_some() {
                let on: Vec<String> = record.on.keys().cloned().collect();
                match store.hold_off(&on) {
                    Ok(held) => crash.paused = held,
                    Err(error) => {
                        tracing::warn!(%error, "could not hold the plugins off after a crash");
                    }
                }
            }
            // An older question nobody answered keeps what it held off.
            if let Some(older) = kept.crash.take() {
                for plugin in older.paused {
                    if !crash.paused.contains(&plugin) {
                        crash.paused.push(plugin);
                    }
                }
            }
            kept.crash = Some(crash);
            if let Err(error) = store.set_safe_mode(&kept) {
                tracing::warn!(%error, "could not keep the question about the last session");
            }
        }
        self.state.plugin_crash.clone_from(&kept.crash);
        self.plugin_safe.kept = kept;
    }

    fn plugins_safe_begin(&mut self, data_dir: &Path) {
        if let Some(plugins) = self.state.plugins.as_mut()
            && plugins.session().is_none()
        {
            let root = Store::open(data_dir).map_or_else(
                |_| data_dir.join("plugins"),
                |store| store.root().to_owned(),
            );
            plugins.begin_session(&root);
        }
    }

    fn plugins_news_watched(&mut self, news: News) -> Vec<AppEffect> {
        let session = self
            .state
            .plugins
            .as_ref()
            .and_then(|plugins| plugins.session().cloned());
        let Some(session) = session else {
            return self.plugins_news(news);
        };
        let plugin = match &news {
            News::Notice(notice) => notice.plugin().map(str::to_owned),
            _ => None,
        };
        if let News::Notice(Notice::Status {
            plugin,
            status: PluginStatus::Faulted { .. } | PluginStatus::Suspended { .. },
        }) = &news
        {
            let name = self
                .state
                .plugins
                .as_ref()
                .and_then(|plugins| plugins.name(plugin))
                .unwrap_or_default();
            session.faulted(plugin.as_str(), &name);
        }
        let _handling = plugin.as_deref().map(|plugin| session.handling(plugin));
        self.plugins_news(news)
    }

    fn plugins_crash_answer(&mut self, answer: CrashAnswer) -> Vec<AppEffect> {
        self.state.plugin_crash = None;
        let Some(crash) = self.plugin_safe.kept.crash.take() else {
            return Vec::new();
        };
        let named = crash
            .plugin
            .as_deref()
            .and_then(|plugin| PluginId::parse(plugin).ok());
        let paused: Vec<PluginId> = crash
            .paused
            .iter()
            .filter_map(|plugin| PluginId::parse(plugin).ok())
            .collect();
        let mut effects = Vec::new();
        match answer {
            CrashAnswer::Keep => {
                for plugin in paused {
                    effects.extend(self.plugins_set_enabled(plugin, true));
                }
            }
            CrashAnswer::TurnOff => {
                for plugin in paused {
                    if Some(&plugin) != named.as_ref() {
                        effects.extend(self.plugins_set_enabled(plugin, true));
                    }
                }
                // Nothing was held off: it is still running, until now.
                if let Some(named) = named
                    && self.plugin_on(&named)
                {
                    effects.extend(self.plugins_set_enabled(named, false));
                }
            }
            CrashAnswer::AllOff => {
                if paused.is_empty() {
                    return self.plugins_turn_all_off();
                }
                self.plugin_safe.kept.all_off = Some(AllOff::with(
                    self.plugin_safe.kept.all_off.as_ref(),
                    crash.paused,
                ));
            }
        }
        self.plugins_safe_save();
        effects.push(AppEffect::Plugin(Effect::Page));
        effects.extend(self.plugins_interface_moved());
        effects
    }

    fn plugins_turn_all_off(&mut self) -> Vec<AppEffect> {
        let on: Vec<String> = self
            .state
            .plugins
            .as_ref()
            .map(|plugins| plugins.on_named().into_keys().collect())
            .unwrap_or_default();
        let mut effects = Vec::new();
        for plugin in &on {
            if let Ok(id) = PluginId::parse(plugin)
                && self.plugin_on(&id)
            {
                effects.extend(self.plugins_set_enabled(id, false));
            }
        }
        if !on.is_empty() {
            self.plugin_safe.kept.all_off =
                Some(AllOff::with(self.plugin_safe.kept.all_off.as_ref(), on));
        }
        // Turning them all off answers the question about the last session.
        self.plugin_safe.kept.crash = None;
        self.state.plugin_crash = None;
        self.plugins_safe_save();
        effects.push(AppEffect::Plugin(Effect::Page));
        effects.extend(self.plugins_interface_moved());
        effects
    }

    fn plugins_turn_back_on(&mut self) -> Vec<AppEffect> {
        let Some(remembered) = self.plugin_safe.kept.all_off.take() else {
            return Vec::new();
        };
        let installed: Vec<PluginId> = self
            .state
            .plugins
            .as_ref()
            .map(|plugins| {
                plugins
                    .statuses()
                    .into_iter()
                    .map(|(plugin, _)| plugin)
                    .collect()
            })
            .unwrap_or_default();
        let mut effects = Vec::new();
        // Off first, so a plugin turned on next never meets one that was to go.
        for plugin in &installed {
            if !remembered
                .plugins
                .iter()
                .any(|kept| kept == plugin.as_str())
                && self.plugin_on(plugin)
            {
                effects.extend(self.plugins_set_enabled(plugin.clone(), false));
            }
        }
        for plugin in &installed {
            if remembered
                .plugins
                .iter()
                .any(|kept| kept == plugin.as_str())
                && !self.plugin_on(plugin)
            {
                effects.extend(self.plugins_set_enabled(plugin.clone(), true));
            }
        }
        self.plugins_safe_save();
        effects.push(AppEffect::Plugin(Effect::Page));
        effects.extend(self.plugins_interface_moved());
        effects
    }

    fn plugins_all_off(&self) -> Vec<String> {
        self.plugin_safe
            .kept
            .all_off
            .as_ref()
            .map(|all_off| all_off.plugins.clone())
            .unwrap_or_default()
    }
}

impl PluginsSafeHelpers for Application {
    fn plugin_on(&self, plugin: &PluginId) -> bool {
        self.state
            .plugins
            .as_ref()
            .is_some_and(|plugins| plugins.on_named().contains_key(plugin.as_str()))
    }

    fn plugins_safe_save(&self) {
        let Some(dir) = self.plugin_safe.dir.as_deref() else {
            return;
        };
        let saved = Store::open(dir).and_then(|store| store.set_safe_mode(&self.plugin_safe.kept));
        if let Err(error) = saved {
            tracing::warn!(%error, "could not write what safe mode remembers");
        }
    }
}
