//! What the interface asks of the plugin system, and what keeps it following the person.

use super::*;

#[doc(hidden)]
pub trait PluginsActions {
    /// Reads the plugin store and starts what must run at the start of a
    /// session, which is what a plugin that intercepts outgoing messages
    /// must: the first message can't go out before it is ready.
    ///
    /// The data directory is where the store and the enabled manifests are.
    /// `events` is the stream a notice goes into as
    /// [`icebreak_protocol::chat::PluginEvent::News`], which is how a hook's answer comes
    /// back: the application doesn't poll for one. It outlives a session, so
    /// the window opens the system once and hands it the same stream again
    /// when a session after a sign-out opens it again.
    ///
    /// The bridge runs the helper as a task on the plugin system's own runtime,
    /// so this can be called from anywhere. The window calls it when a session starts
    /// and again when the page asks for something with no system open, so a
    /// plugin installed with nothing running installs rather than being
    /// refused; with it open already, this is one check and opens nothing.
    /// Before it, and in a build or a run without plugins, every tap is one
    /// check of [`super::AppState::plugins`].
    /// `version` is the program's own version, which a plugin reads as
    /// `app.version`; only the root package knows it.
    fn open_plugins(
        &mut self,
        data_dir: &Path,
        version: &str,
        events: UnboundedSender<Event>,
    ) -> Vec<AppEffect>;
    /// Carries out what the interface asked of the plugin system.
    fn plugins_action(&mut self, action: Action) -> Vec<AppEffect>;
    /// Asks the plugin that ranks the quick switcher about what it found for
    /// the search now in it, when one does.
    fn plugins_rank_switcher(&mut self);
    /// Follows where the person is: the plugins turned off in the open
    /// conversation's server, or in DMs, show nothing there, and the window
    /// builds their changes to it again without them. Called after every
    /// action and event, so it costs a comparison while nothing moved.
    fn plugins_place_moved(&mut self) -> Vec<AppEffect>;
    /// Counts a Discord request made for a plugin, and puts up the warning
    /// when it came close to a limit, reached it or went over. Nothing is held
    /// back here: Discord's limits pace the plugin, and the person decides.
    fn plugins_rate(&mut self, plugin: &str, note: &icebreak_plugins_store::rates::Note);
    /// Starts a plugin again: a development folder's from its folder, which
    /// reads any change in it, and any other by turning it off and on, which
    /// clears a suspension.
    fn plugins_restart(&mut self, plugin: &str) -> Vec<AppEffect>;
    /// Takes the ask off the screen, because it has its answer or because
    /// nothing is left to ask about it.
    fn close_consent(&mut self) -> Vec<AppEffect>;
    /// Tells the plugins whether the interface is dark, which `app.theme_mode`
    /// answers. The theme is the window's, so this is called from there.
    fn plugins_theme(&mut self, dark: bool);
}
impl PluginsActions for Application {
    fn open_plugins(
        &mut self,
        data_dir: &Path,
        version: &str,
        events: UnboundedSender<Event>,
    ) -> Vec<AppEffect> {
        // `--no-plugins` reads nothing and starts nothing, as a build without
        // the feature does.
        if !icebreak_app_state::plugins::plugins_allowed() {
            return vec![];
        }
        // What the last run left, before anything reads the store: a run that
        // didn't close properly may hold plugins off until the person answers.
        self.plugins_safe_start(data_dir);
        // The bridge's work runs on a runtime of its own, made on first use
        // (`icebreak_app_state::plugins::tasks`), and nothing here blocks on a runtime, so
        // this may be called with another runtime's handle entered, as iced
        // enters the background runtime around every `update`.
        let wake: Arc<dyn Fn(Notice) + Send + Sync> = Arc::new(move |notice| {
            let _ = events.send(Event::Plugin(PluginEvent::News(News::Notice(notice))));
        });
        let mut plugins = match PluginState::open(data_dir, version, wake) {
            Ok(plugins) => plugins,
            Err(error) => {
                tracing::warn!(
                    error = format!("{error:#}"),
                    "could not read the plugin store; starting without plugins"
                );
                // The page says what can't be done, and this says why.
                self.state
                    .show_error(format!("The plugin system couldn't start: {error:#}"));
                return vec![];
            }
        };
        plugins.start();
        let statuses = plugins.statuses();
        let watching = plugins.enabled();
        self.state.plugins = Some(Box::new(plugins));
        self.plugins_safe_begin(data_dir);
        self.watch_gateway(watching);
        let mut effects: Vec<AppEffect> = statuses
            .into_iter()
            .map(|(plugin, status)| AppEffect::Plugin(Effect::Status { plugin, status }))
            .collect();
        // What the plugins installed from Settings change in the window, which
        // the interface builds once it has the store to read them from.
        effects.extend(self.plugins_interface_moved());
        effects
    }

    fn plugins_action(&mut self, action: Action) -> Vec<AppEffect> {
        match action {
            Action::SetEnabled { plugin, enabled } => self.plugins_set_enabled(plugin, enabled),
            Action::SetPlaceOn { plugin, place, on } => {
                let Some(plugins) = self.state.plugins.as_ref() else {
                    return Vec::new();
                };
                let mut scope = plugins.scope(&plugin);
                scope.set(&icebreak_plugins_store::scopes::Place::named(&place), on);
                self.plugins_set_scope(plugin, scope)
            }
            Action::Crash(answer) => self.plugins_crash_answer(answer),
            Action::DismissRateWarning => {
                self.state.plugin_rate_warning = None;
                Vec::new()
            }
            Action::ShowBlocked { message } => {
                if let Some(slots) = self.state.plugin_slots.as_mut() {
                    slots.reveal(&message);
                }
                Vec::new()
            }
            Action::SetScopeOnly { plugin, only } => {
                let Some(plugins) = self.state.plugins.as_ref() else {
                    return Vec::new();
                };
                let mut scope = plugins.scope(&plugin);
                let known: Vec<String> = self
                    .state
                    .servers
                    .iter()
                    .filter(|server| server.discord)
                    .map(|server| server.id.clone())
                    .collect();
                scope.set_only(only, &known);
                self.plugins_set_scope(plugin, scope)
            }
            Action::AnswerConsent {
                plugin,
                host,
                allow,
                remember,
            } => self.plugins_answer_consent(&plugin, &host, allow, remember),
            Action::Command { plugin, invocation } => self.plugins_run(plugin, invocation),
            Action::StopRecording => {
                if let Some(recording) = &self.plugin_recorder {
                    recording.stop_for_person();
                }
                vec![]
            }
            Action::SignInPasted { plugin, text } => {
                let result = match self.state.plugins.as_ref() {
                    Some(plugins) => plugins.sign_in_pasted(&plugin, &text),
                    None => Ok(()),
                };
                match result {
                    Ok(()) => self.state.plugin_sign_in = None,
                    // The dialog stays up for another try.
                    Err(error) => self.state.show_error(format!("{error:#}")),
                }
                vec![AppEffect::Plugin(Effect::Page)]
            }
            Action::SignInClosed(plugin) => {
                if let Some(plugins) = self.state.plugins.as_ref() {
                    plugins.sign_in_closed(&plugin);
                }
                self.state.plugin_sign_in = None;
                vec![AppEffect::Plugin(Effect::Page)]
            }
            Action::SignInLink { plugin, query } => {
                let result = match (PluginId::parse(&plugin), self.state.plugins.as_ref()) {
                    (Ok(id), Some(plugins)) => plugins.sign_in_link(&id, &query),
                    (Err(_), _) => Err(anyhow::anyhow!("that sign-in link names no plugin")),
                    (_, None) => Err(anyhow::anyhow!("plugins are off")),
                };
                match result {
                    Ok(()) => self.state.plugin_sign_in = None,
                    Err(error) => {
                        self.state
                            .show_error(format!("A sign-in link was ignored: {error:#}"));
                    }
                }
                vec![AppEffect::Plugin(Effect::Page)]
            }
            Action::AnswerPowerful {
                plugin,
                capability,
                allow,
                folder,
            } => {
                let ask = self
                    .state
                    .plugin_powerful
                    .take_if(|ask| ask.plugin == plugin && ask.capability == capability);
                let allow = allow && ask.is_some();
                if let Some(plugins) = self.state.plugins.as_mut()
                    && let Err(error) = plugins.answer_powerful(&plugin, capability, allow, folder)
                {
                    self.state
                        .show_error(format!("Couldn't keep that answer: {error:#}"));
                }
                vec![AppEffect::Plugin(Effect::Page)]
            }
            Action::SetPowerful(enabled) => {
                if let Some(plugins) = self.state.plugins.as_mut()
                    && let Err(error) = plugins.set_powerful_enabled(enabled)
                {
                    self.state
                        .show_error(format!("Couldn't change that: {error:#}"));
                }
                vec![AppEffect::Plugin(Effect::Page)]
            }
            Action::StopAgent(plugin) => {
                if let Some(plugins) = self.state.plugins.as_mut()
                    && let Err(error) = plugins.revoke_powerful(
                        &plugin,
                        icebreak_plugin_api::capability::Capability::MessagesSendAgent,
                    )
                {
                    self.state
                        .show_error(format!("Couldn't stop it: {error:#}"));
                }
                if self
                    .state
                    .plugin_agent
                    .as_ref()
                    .is_some_and(|shown| shown.plugin == plugin)
                {
                    self.state.plugin_agent = None;
                }
                vec![AppEffect::Plugin(Effect::Page)]
            }
            Action::Opened {
                plugin,
                call,
                opened,
            } => {
                self.plugin_saves.remove(&plugin);
                let answer = match opened {
                    Ok(None) => HostReturn::Ok(serde_json::json!({ "opened": false })),
                    Ok(Some(file)) => {
                        let body = self.state.plugins.as_ref().map(|plugins| {
                            plugins.keep_opened(&plugin, file.path.clone(), file.bytes)
                        });
                        match serde_json::to_value(icebreak_plugin_api::call::FileOpened {
                            opened: body.is_some(),
                            body,
                            name: Some(file.name),
                            bytes: Some(file.bytes),
                            kind: Some(file.kind),
                        }) {
                            Ok(value) => HostReturn::Ok(value),
                            Err(error) => HostReturn::Error {
                                message: error.to_string(),
                            },
                        }
                    }
                    // The person is told too: the size is theirs to see.
                    Err(message) => {
                        self.state.show_error(message.clone());
                        HostReturn::Error { message }
                    }
                };
                if let Some(plugins) = self.state.plugins.as_mut() {
                    plugins.answer_call(&plugin, call, answer);
                }
                Vec::new()
            }
            Action::Saved {
                plugin,
                call,
                saved,
            } => {
                self.plugin_saves.remove(&plugin);
                let answer = match saved {
                    Ok(name) => match serde_json::to_value(icebreak_plugin_api::call::FileSaved {
                        saved: name.is_some(),
                        name,
                    }) {
                        Ok(value) => HostReturn::Ok(value),
                        Err(error) => HostReturn::Error {
                            message: error.to_string(),
                        },
                    },
                    Err(message) => HostReturn::Error { message },
                };
                if let Some(plugins) = self.state.plugins.as_mut() {
                    plugins.answer_call(&plugin, call, answer);
                }
                Vec::new()
            }
            Action::AskLink(url) => {
                self.state.plugin_link = None;
                if let Some(plugins) = self.state.plugins.as_mut() {
                    let ids = plugins.link_open(&url);
                    if !ids.is_empty() {
                        self.state.plugin_link = Some(LinkAsk {
                            url,
                            ids,
                            offers: Vec::new(),
                        });
                    }
                }
                Vec::new()
            }
            Action::LinkClosed => {
                self.state.plugin_link = None;
                Vec::new()
            }
            Action::HideRetained(item) => {
                if self
                    .state
                    .messages
                    .iter()
                    .any(|message| message.deleted && message.item == item)
                {
                    let kept: Vec<_> = self
                        .state
                        .messages
                        .iter()
                        .filter(|message| !(message.deleted && message.item == item))
                        .cloned()
                        .collect();
                    self.state.messages = Arc::new(kept);
                    self.state.retained_at.remove(&item);
                    if let (Some(room), Some(plugins)) =
                        (self.state.selected.clone(), self.state.plugins.as_mut())
                    {
                        plugins.retained.forget(&room, &item);
                    }
                }
                Vec::new()
            }
            Action::Caret { caret, selection } => {
                self.plugin_caret = self
                    .state
                    .selected
                    .clone()
                    .map(|room| (room, caret, selection));
                Vec::new()
            }
            Action::WantPictures(wanted) => {
                if let Some(plugins) = self.state.plugins.as_mut() {
                    plugins.want_pictures(&wanted);
                }
                Vec::new()
            }
        }
    }

    fn plugins_rank_switcher(&mut self) {
        let Some(plugins) = self.state.plugins.as_ref() else {
            return;
        };
        if !plugins.ranks_switcher() {
            return;
        }
        let Some(query) = self.state.switcher.clone() else {
            return;
        };
        use icebreak_plugin_api::hook::{SwitcherPending, SwitcherPlace};
        let places: Vec<SwitcherPlace> = self
            .state
            .switcher_places()
            .iter()
            .take(SwitcherPending::MAX_PLACES)
            .map(|place| match place {
                icebreak_app_state::Place::Room(room) => SwitcherPlace {
                    id: room.id.clone(),
                    name: room.name.clone(),
                    kind: if room.direct {
                        "dm"
                    } else if room.voice {
                        "voice"
                    } else {
                        "channel"
                    }
                    .to_owned(),
                },
                icebreak_app_state::Place::Server(server) => SwitcherPlace {
                    id: server.id.clone(),
                    name: server.name.clone(),
                    kind: "server".to_owned(),
                },
            })
            .collect();
        if let Some(plugins) = self.state.plugins.as_mut() {
            plugins.switcher_rank(SwitcherPending { query, places });
        }
    }

    fn plugins_place_moved(&mut self) -> Vec<AppEffect> {
        let (Some(plugins), Some(slots)) = (
            self.state.plugins.as_ref(),
            self.state.plugin_slots.as_mut(),
        ) else {
            return Vec::new();
        };
        let overlays = &mut self.state.plugin_overlays;
        let changes = plugins.scope_changes();
        let room = self.state.selected.as_deref();
        if self
            .plugin_place_seen
            .as_ref()
            .is_some_and(|(seen, at)| seen.as_deref() == room && *at == changes)
        {
            return Vec::new();
        }
        self.plugin_place_seen = Some((room.map(str::to_owned), changes));
        let place = room.map_or(
            icebreak_plugins_store::scopes::Place::Unscoped,
            icebreak_plugins_store::scopes::Place::of_room,
        );
        let off = plugins.off_in(&place);
        let off: Vec<&str> = off.iter().map(PluginId::as_str).collect();
        // A plugin turned off here floats nothing over the window here: its
        // overlay goes at once, and starts fresh where it runs again.
        let mut overlay = false;
        for id in &off {
            overlay |= overlays.remove(*id).is_some();
        }
        let moved = slots.set_off_here(&off);
        let mut effects = Vec::new();
        if moved {
            effects.push(AppEffect::Plugin(Effect::Slots));
            effects.push(AppEffect::Plugin(Effect::Interface));
        }
        if overlay {
            effects.push(AppEffect::Plugin(Effect::Overlay));
        }
        effects
    }

    fn plugins_rate(&mut self, plugin: &str, note: &icebreak_plugins_store::rates::Note) {
        let Ok(id) = PluginId::parse(plugin) else {
            return;
        };
        let Some(warning) = self
            .state
            .plugins
            .as_ref()
            .and_then(|plugins| plugins.note_rate(&id, note))
        else {
            return;
        };
        // A worse warning still showing isn't replaced by a milder one.
        let now = icebreak_text::clock::now_ms();
        if self
            .state
            .plugin_rate_warning
            .as_ref()
            .is_some_and(|shown| {
                shown.level > warning.level && now.saturating_sub(shown.at) < 12_000
            })
        {
            return;
        }
        let name = self.plugin_name(&id);
        let route = self.route_words(&warning.route);
        tracing::warn!(plugin, route = %warning.route, level = ?warning.level, recent = warning.recent, "a plugin's Discord requests are near the rate limit");
        self.state.plugin_rate_warning = Some(RateShown {
            plugin: id,
            name: name.clone(),
            words: warning.words(&name, &route),
            level: warning.level,
            at: now,
        });
    }

    fn plugins_restart(&mut self, plugin: &str) -> Vec<AppEffect> {
        let Ok(id) = PluginId::parse(plugin) else {
            return Vec::new();
        };
        let folder = self.state.plugins.as_ref().and_then(|plugins| {
            plugins
                .package_folder(plugin)
                .map(std::path::Path::to_owned)
        });
        if let (Some(folder), Some(plugins)) = (folder, self.state.plugins.as_mut()) {
            if let Err(error) = plugins.load_folder(&folder) {
                self.state
                    .show_error(format!("Couldn't reload {plugin}: {error:#}"));
            }
            return vec![AppEffect::Plugin(Effect::Page)];
        }
        let mut effects = self.plugins_set_enabled(id.clone(), false);
        effects.extend(self.plugins_set_enabled(id, true));
        effects.push(AppEffect::Plugin(Effect::Page));
        effects
    }

    fn close_consent(&mut self) -> Vec<AppEffect> {
        if self.state.plugin_consent.take().is_some() {
            return vec![AppEffect::Plugin(Effect::Consent(None))];
        }
        vec![]
    }

    fn plugins_theme(&mut self, dark: bool) {
        if let Some(plugins) = self.state.plugins.as_ref() {
            plugins.world().publish_theme(dark);
        }
    }
}
