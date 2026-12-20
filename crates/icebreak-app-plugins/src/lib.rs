//! The application's side of the plugin system: what the interface asks the
//! plugins to do, what they report back, and where the events the application
//! already sees reach the plugins that subscribed to them.
//!
//! Nothing here runs while no plugin is enabled. [`super::AppState::plugins`]
//! is `None` then, which is the one check every tap below makes first, and the
//! helper process doesn't exist at all. A tap that costs more than that —
//! building an event, serializing a message — happens only past it.

#![allow(
    hidden_glob_reexports,
    reason = "the behaviour modules share names with the state's, which are `state::plugins::…`"
)]

use crate::prelude::*;
use icebreak_app_state::chat::Command;
use icebreak_app_state::chat::Event;
use icebreak_app_state::network::Network;
use icebreak_app_state::plugins::PluginState;
use icebreak_app_state::plugins::state::{Notice, PreSend};
use icebreak_app_state::{Action as AppAction, Application, Compose, Effect as AppEffect};
use icebreak_plugin_api::PluginId;
use icebreak_plugin_api::call::{CommandInvocation, HostReturn, ReactionCount};
use icebreak_plugin_api::event::{EventEnvelope, EventKind, Network as PluginNetwork, RoomView};
use icebreak_plugin_api::hook::{AttachmentPending, Draft, LockedEmoji, LockedSticker};
use icebreak_plugin_api::manifest::{CommandDecl, OptionKind};
pub use icebreak_plugin_types::News;
pub use icebreak_plugin_types::{content_type, envelope};
use serde_json::Value;
use std::path::Path;
use std::sync::Arc;
use tokio::sync::mpsc::UnboundedSender;

pub use account::PluginsAccountActions;
pub use calls::PluginsCallsActions;
pub use compose::PluginsComposeActions;
pub use events::PluginsEventsActions;
pub use glue::{PluginsGlueActions, PluginsGlueQueries};
pub use icebreak_app_state::state::plugins::*;
pub use more::key_envelope;
pub use more::{PluginsMoreActions, PluginsMoreQueries};
pub use page::{PluginsPageActions, PluginsPageQueries};
pub use safe::PluginsSafeActions;

/// What the window asks of this area.
pub trait PluginsQueries {
    /// A route as a person reads it: the channel or server it's about by
    /// name, where this account knows it.
    fn route_words(&self, route: &str) -> String;
    /// The plugins that are on, with whether each runs in `place` (a server's
    /// id or `dms`): what a server's menu lists under Plugins.
    fn plugins_in_place(&self, place: &str) -> Vec<(PluginId, String, bool)>;
}

#[doc(hidden)]
pub trait PluginsActions {
    /// Reads the plugin store and starts what must run at the start of a
    /// session, which is what a plugin that intercepts outgoing messages
    /// must: the first message can't go out before it is ready.
    ///
    /// The data directory is where the store and the enabled manifests are.
    /// `events` is the stream a notice goes into as
    /// [`icebreak_app_state::chat::Event::Plugin`], which is how a hook's answer comes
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
    /// Follows where the person is: the plugins turned off in the open
    /// conversation's server, or in DMs, show nothing there, and the window
    /// builds their changes to it again without them. Called after every
    /// action and event, so it costs a comparison while nothing moved.
    fn plugins_place_moved(&mut self) -> Vec<AppEffect>;
    /// Counts a Discord request made for a plugin, and puts up the warning
    /// when it came close to a limit, reached it or went over. Nothing is held
    /// back here: Discord's limits pace the plugin, and the person decides.
    fn plugins_rate(&mut self, plugin: &str, note: &icebreak_app_state::plugins::rates::Note);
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

#[doc(hidden)]
pub trait PluginsHelpers {
    /// Whether the plugin system is on, which every tap asks before it builds
    /// anything: one check of an `Option` and one of a field.
    fn plugins_on(&self) -> bool;
    /// Tells the Discord gateway's tap whether a plugin may be watching, and
    /// which kinds one subscribed to.
    ///
    /// The gateway reports every message and reaction the account may read,
    /// whether or not a conversation shows it, so that tap is the only place
    /// a plugin hears of a conversation that isn't on screen. It is off
    /// unless the plugin system says otherwise, which keeps that path at one
    /// relaxed load, and the mask it sends along keeps an event nobody
    /// subscribed to at one more.
    fn watch_gateway(&self, watching: bool);
    /// The kinds of event the plugins that run subscribed to, as the bridge's
    /// own one-bit-per-kind mask.
    ///
    /// It is read from the same number the bridge reads before it writes an
    /// event, so the gateway builds a payload for exactly the kinds that would
    /// be handed on. The enabled set is the only thing that changes it, and the
    /// two places that change that call [`Self::watch_gateway`].
    #[cfg(feature = "discord")]
    fn plugin_kinds(&self) -> u64;
    /// Turns a plugin on or off. The state it settles in comes back as a
    /// [`Notice::Status`], which the page shows, so nothing is guessed here.
    /// Changes where a plugin runs. What it drew under rows and the badges it
    /// gave go, and what it said of how people look and of code blocks, and
    /// the rows on screen are asked again: a plugin now off here draws nothing
    /// here, and one now on draws what it would have.
    fn plugins_set_scope(
        &mut self,
        plugin: PluginId,
        scope: icebreak_app_state::plugins::scopes::Scope,
    ) -> Vec<AppEffect>;
    fn plugins_set_enabled(&mut self, plugin: PluginId, enabled: bool) -> Vec<AppEffect>;
    /// Answers a plugin's request to reach a host, which is what completes the
    /// `http.fetch` kept waiting for it.
    ///
    /// The answer is kept first and the requests let go second: a request let go
    /// before its answer is written asks the same question again.
    fn plugins_answer_consent(
        &mut self,
        plugin: &PluginId,
        host: &str,
        allow: bool,
        remember: bool,
    ) -> Vec<AppEffect>;
    /// Runs a command the plugin system declares.
    ///
    /// The answer arrives as [`Notice::Command`] on the application's own event
    /// path, which is why nothing is returned here: the composer is already
    /// empty by the time the plugin replies.
    fn plugins_run(&mut self, plugin: PluginId, invocation: CommandInvocation) -> Vec<AppEffect>;
    /// The network of the conversation on screen, for the events that are
    /// about Icebreak rather than about a room: a plugin watching one network
    /// still hears that the window lost focus.
    fn on_screen_network(&self) -> PluginNetwork;
}

/// Copies the file the person picked into `hold`, refusing one over
/// `max_bytes` before any of it is copied, and reads its type. Done off the
/// window's thread, by the task that ran the dialog.
pub fn hold_opened(
    picked: &std::path::Path,
    hold: &std::path::Path,
    max_bytes: u64,
) -> Result<OpenedFile, String> {
    use std::io::Read as _;
    let name = picked
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_owned());
    let size = std::fs::metadata(picked)
        .map_err(|error| format!("{name} couldn't be read: {error}"))?
        .len();
    if size > max_bytes {
        return Err(format!(
            "{name} is {}, and a plugin can open files up to {}",
            size_text(size),
            size_text(max_bytes)
        ));
    }
    if let Some(folder) = hold.parent() {
        std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    }
    let mut source =
        std::fs::File::open(picked).map_err(|error| format!("{name} couldn't be read: {error}"))?;
    let mut head = [0u8; 16];
    let read = source.read(&mut head).map_err(|error| error.to_string())?;
    let mut copy = std::fs::File::create(hold).map_err(|error| error.to_string())?;
    std::io::Write::write_all(&mut copy, &head[..read]).map_err(|error| error.to_string())?;
    // Never more than the cap, though the file grew since it was measured.
    let copied = std::io::copy(&mut source.take(max_bytes - read as u64 + 1), &mut copy)
        .map_err(|error| error.to_string())?
        + read as u64;
    if copied > max_bytes {
        let _ = std::fs::remove_file(hold);
        return Err(format!("{name} grew past the size a plugin can open"));
    }
    Ok(OpenedFile {
        kind: icebreak_plugin_api::call::FileOpened::type_of(&name, &head[..read]).to_owned(),
        name,
        bytes: copied,
        path: hold.to_owned(),
    })
}

pub mod account;
pub mod calls;
pub mod compose;
pub mod events;
pub mod glue;
pub mod more;
pub mod page;
pub mod safe;
impl PluginsQueries for Application {
    fn route_words(&self, route: &str) -> String {
        let mut out = Vec::new();
        let mut previous = "";
        for segment in route.split('/') {
            let named = match previous {
                "channels" => self
                    .state
                    .rooms
                    .iter()
                    .find(|room| {
                        icebreak_app_state::discord::parse_room(&room.id)
                            .is_some_and(|(_, channel)| channel == segment)
                    })
                    .map(|room| format!("#{}", room.name)),
                "guilds" => self
                    .state
                    .servers
                    .iter()
                    .find(|server| server.id == icebreak_app_state::discord::server_id(segment))
                    .map(|server| server.name.clone()),
                _ => None,
            };
            out.push(named.unwrap_or_else(|| segment.to_owned()));
            previous = segment;
        }
        out.join("/")
    }

    fn plugins_in_place(&self, place: &str) -> Vec<(PluginId, String, bool)> {
        let Some(plugins) = self.state.plugins.as_ref() else {
            return Vec::new();
        };
        let place = icebreak_app_state::plugins::scopes::Place::named(place);
        plugins
            .listed()
            .into_iter()
            .filter(|listed| listed.enabled)
            .map(|listed| {
                let on = plugins.runs_in(&listed.manifest.id, &place);
                (listed.manifest.id, listed.manifest.name, on)
            })
            .collect()
    }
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
            let _ = events.send(Event::Plugin(News::Notice(notice)));
        });
        let mut plugins = match PluginState::open(data_dir, version, wake) {
            Ok(plugins) => plugins,
            Err(error) => {
                tracing::warn!(
                    error = format!("{error:#}"),
                    "could not read the plugin store; starting without plugins"
                );
                // The page says what can't be done, and this says why.
                self.state.notice = Some(format!("The plugin system couldn't start: {error:#}"));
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
                scope.set(
                    &icebreak_app_state::plugins::scopes::Place::named(&place),
                    on,
                );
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
                    Err(error) => self.state.notice = Some(format!("{error:#}")),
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
                        self.state.notice = Some(format!("A sign-in link was ignored: {error:#}"));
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
                    self.state.notice = Some(format!("Couldn't keep that answer: {error:#}"));
                }
                vec![AppEffect::Plugin(Effect::Page)]
            }
            Action::SetPowerful(enabled) => {
                if let Some(plugins) = self.state.plugins.as_mut()
                    && let Err(error) = plugins.set_powerful_enabled(enabled)
                {
                    self.state.notice = Some(format!("Couldn't change that: {error:#}"));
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
                    self.state.notice = Some(format!("Couldn't stop it: {error:#}"));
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
                        self.state.notice = Some(message.clone());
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
            icebreak_app_state::plugins::scopes::Place::Unscoped,
            |room| icebreak_app_state::plugins::scopes::Place::of_room(room),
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

    fn plugins_rate(&mut self, plugin: &str, note: &icebreak_app_state::plugins::rates::Note) {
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
        let now = icebreak_app_state::clock::now_ms();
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
                self.state.notice = Some(format!("Couldn't reload {plugin}: {error:#}"));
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

impl PluginsHelpers for Application {
    fn plugins_on(&self) -> bool {
        self.state
            .plugins
            .as_ref()
            .is_some_and(|plugins| plugins.enabled())
    }

    fn watch_gateway(&self, watching: bool) {
        #[cfg(feature = "discord")]
        icebreak_discord_text::discord_text::watch_messages(watching, self.plugin_kinds());
        #[cfg(not(feature = "discord"))]
        let _ = watching;
    }

    #[cfg(feature = "discord")]
    fn plugin_kinds(&self) -> u64 {
        let Some(plugins) = self.state.plugins.as_deref() else {
            return 0;
        };
        EventKind::ALL
            .into_iter()
            .filter(|kind| plugins.subscribes(*kind))
            .map(icebreak_app_state::plugins::registry::Subscriptions::bit)
            .fold(0, |mask, bit| mask | bit)
    }

    fn plugins_set_scope(
        &mut self,
        plugin: PluginId,
        scope: icebreak_app_state::plugins::scopes::Scope,
    ) -> Vec<AppEffect> {
        let Some(plugins) = self.state.plugins.as_mut() else {
            return Vec::new();
        };
        match plugins.set_scope(&plugin, scope) {
            Ok(false) => return Vec::new(),
            Ok(true) => {}
            Err(error) => {
                self.state.notice = Some(format!(
                    "Where {plugin} runs changed, and couldn't be written down, so it lasts until Icebreak closes: {error:#}"
                ));
            }
        }
        let mut effects = vec![
            AppEffect::Plugin(Effect::Page),
            AppEffect::Plugin(Effect::Slots),
        ];
        if let Some(plugins) = self.state.plugins.as_mut() {
            if plugins.forget_identities() {
                effects.push(AppEffect::Plugin(Effect::Identity));
            }
            if plugins.forget_code_blocks() {
                effects.push(AppEffect::Plugin(Effect::CodeBlocks));
            }
        }
        if let Some(slots) = &mut self.state.plugin_slots {
            slots.forget_decorations(plugin.as_str());
        }
        // The member list's badges are asked for again too; the other
        // plugins' stay drawn until they answer.
        self.badges_again = true;
        if let Some(room) = self.state.selected.clone()
            && !self.visible_messages.is_empty()
        {
            let items = self.visible_messages.clone();
            self.plugins_decorate_visible(&room, &items);
            self.plugins_colour_code_visible(&room, &items);
        }
        effects.extend(self.plugins_place_moved());
        effects
    }

    fn plugins_set_enabled(&mut self, plugin: PluginId, enabled: bool) -> Vec<AppEffect> {
        let (result, watching) = match self.state.plugins.as_mut() {
            Some(plugins) => (plugins.set_enabled(&plugin, enabled), plugins.enabled()),
            None => return vec![],
        };
        if let Err(error) = result {
            self.state.notice = Some(format!(
                "Couldn't {} {plugin}: {error}",
                if enabled { "enable" } else { "disable" }
            ));
            return vec![];
        }
        // Turning the last plugin off takes the gateway's tap with it.
        self.watch_gateway(watching);
        // Turning a plugin off closes its dialog: the request it was asking
        // about has already been refused, and the question is no longer one.
        if !enabled
            && self
                .state
                .plugin_consent
                .as_ref()
                .is_some_and(|ask| ask.plugin == plugin)
        {
            return self.close_consent();
        }
        vec![]
    }

    fn plugins_answer_consent(
        &mut self,
        plugin: &PluginId,
        host: &str,
        allow: bool,
        remember: bool,
    ) -> Vec<AppEffect> {
        let pattern = match icebreak_plugin_api::capability::HostPattern::parse(host) {
            Ok(pattern) => pattern,
            Err(error) => {
                self.state.notice = Some(format!("Couldn't answer about {host}: {error}"));
                return self.close_consent();
            }
        };
        let lasts = if remember {
            icebreak_app_state::plugins::grants::Lasts::Stored
        } else {
            icebreak_app_state::plugins::grants::Lasts::Session
        };
        if let Some(plugins) = self.state.plugins.as_ref()
            && let Err(error) = plugins.answer_consent(plugin, &pattern, allow, lasts)
        {
            self.state.notice = Some(format!("Couldn't answer about {host}: {error:#}"));
        }
        self.close_consent()
    }

    fn plugins_run(
        &mut self,
        plugin: PluginId,
        mut invocation: CommandInvocation,
    ) -> Vec<AppEffect> {
        // A command is typed in the room on screen, which is the one its
        // answer goes to.
        if invocation.room.is_none() {
            invocation.room.clone_from(&self.state.selected);
        }
        if let Some(plugins) = self.state.plugins.as_mut() {
            plugins.run_command(&plugin, invocation);
        }
        vec![]
    }

    fn on_screen_network(&self) -> PluginNetwork {
        self.state.selected.as_deref().map_or_else(
            || {
                plugin_network(Network::of(
                    self.state.account.as_deref().unwrap_or_default(),
                ))
            },
            |room| plugin_network(Network::of(room)),
        )
    }
}

/// The commands the enabled plugins declare, which a `/` in the composer is
/// matched against.
///
/// The network an event came from, as the plugin API names it.
fn plugin_network(network: Network) -> PluginNetwork {
    match network {
        Network::Discord => PluginNetwork::Discord,
        Network::Matrix => PluginNetwork::Matrix,
    }
}

/// The server a room id belongs to, as the plugin API names one: nothing for a
/// DM or a room no server holds, which is one answer for that person
/// everywhere.
fn plugin_server(room: &str) -> Option<String> {
    icebreak_app_state::discord::parse_room(room)
        .map(|(server, _)| server.to_owned())
        .filter(|server| server != icebreak_app_state::discord::DM_GUILD)
}

/// Draws a profile as a plugin says its person looks.
///
/// A field the plugin left out stays as Icebreak had it, which is why every
/// surface can apply an answer over what it already knows. The name colour is a
/// style of one colour, the way the profile editor writes one.
fn decorate_profile(
    profile: &mut icebreak_app_state::chat::Profile,
    identity: &icebreak_plugin_api::identity::Identity,
) {
    let identity = &identity.at(icebreak_plugin_api::identity::IdentityPlace::Profile);
    if let Some(name) = &identity.display_name {
        profile.name.clone_from(name);
    }
    if let Some(colour) = identity.name_colour {
        profile.style = Some(Arc::new(icebreak_app_state::chat::NameStyle::new(
            0,
            1,
            &[colour],
        )));
    }
    if let Some(avatar) = &identity.avatar {
        profile.avatar = Some(avatar.clone());
    }
    if let Some(banner) = &identity.banner {
        profile.banner = Some(banner.clone());
    }
    if let Some(decoration) = &identity.decoration {
        profile.decoration = Some(Arc::from(decoration.as_str()));
    }
    if let Some(pronouns) = &identity.pronouns {
        profile.pronouns.clone_from(pronouns);
    }
    if let Some(theme) = identity.theme_colours {
        profile.theme = Some(theme);
    }
}

/// The interface redraws the slots plugins draw in, or nothing does.
///
/// A tree that came again unchanged, or a slot emptied twice, draws nothing: the
/// interface is left alone until something it shows has changed.
fn redraw_if(changed: bool) -> Vec<AppEffect> {
    if changed {
        vec![AppEffect::Plugin(Effect::Slots)]
    } else {
        Vec::new()
    }
}

/// The interface redraws the profile card, because how its person looks has
/// changed under it.
fn redraw_identity() -> Vec<AppEffect> {
    vec![AppEffect::Plugin(Effect::Identity)]
}

/// The interface lays a row's text out again, because a code block on screen
/// was coloured, coloured differently, or lost its colours.
fn redraw_code_blocks_if(changed: bool) -> Vec<AppEffect> {
    if changed {
        vec![AppEffect::Plugin(Effect::CodeBlocks)]
    } else {
        Vec::new()
    }
}

/// The command `/name option…` names among those `declared`, with its options
/// as the manifest types them.
///
/// Options are `key=value` pairs separated by spaces, and a value may be
/// quoted to keep its spaces: `/note text="two words"`. An option the
/// declaration doesn't list, one whose value isn't its type, or a required one
/// left out leaves the whole line as text, because a `/` the composer doesn't
/// understand has always gone to the conversation as it was written.
pub fn parse_command(
    text: &str,
    declared: &[(PluginId, CommandDecl)],
) -> Option<(PluginId, CommandInvocation)> {
    let rest = text.trim_start().strip_prefix('/')?;
    let (name, rest) = match rest.find(char::is_whitespace) {
        Some(cut) => (&rest[..cut], &rest[cut..]),
        None => (rest, ""),
    };
    let (plugin, command) = declared.iter().find(|(_, command)| command.name == name)?;
    let mut options = serde_json::Map::new();
    for (key, value) in options_of(rest)? {
        let declared = command.options.iter().find(|option| option.name == key)?;
        if options.contains_key(key) {
            return None;
        }
        options.insert(key.to_owned(), typed(value, declared.kind)?);
    }
    if command
        .options
        .iter()
        .any(|option| option.required && !options.contains_key(&option.name))
    {
        return None;
    }
    Some((
        plugin.clone(),
        CommandInvocation {
            name: command.name.clone(),
            options,
            room: None,
        },
    ))
}

/// The `key=value` pairs written after a command's name, with the quotes taken
/// off a value that has them.
pub fn options_of(mut rest: &str) -> Option<Vec<(&str, &str)>> {
    let mut pairs = Vec::new();
    rest = rest.trim();
    while !rest.is_empty() {
        let (key, after) = rest.split_once('=')?;
        let key = key.trim();
        if key.is_empty() || key.contains(char::is_whitespace) {
            return None;
        }
        let after = after.trim_start();
        if let Some(quoted) = after.strip_prefix('"') {
            let (value, after) = quoted.split_once('"')?;
            pairs.push((key, value));
            rest = after.trim_start();
        } else {
            rest = match after.find(char::is_whitespace) {
                Some(cut) => {
                    pairs.push((key, &after[..cut]));
                    &after[cut..]
                }
                None => {
                    pairs.push((key, after));
                    ""
                }
            }
            .trim_start();
        }
    }
    Some(pairs)
}

/// One option's value, as the type its declaration gives it.
fn typed(value: &str, kind: OptionKind) -> Option<Value> {
    match kind {
        OptionKind::String | OptionKind::Choice | OptionKind::Person | OptionKind::Channel => {
            Some(Value::String(value.to_owned()))
        }
        OptionKind::Bool => match value.to_ascii_lowercase().as_str() {
            "true" | "yes" | "on" => Some(Value::Bool(true)),
            "false" | "no" | "off" => Some(Value::Bool(false)),
            _ => None,
        },
        OptionKind::Integer => value.parse::<i64>().ok().map(Value::from),
        OptionKind::Number => value
            .parse::<f64>()
            .ok()
            .and_then(serde_json::Number::from_f64)
            .map(Value::Number),
    }
}

/// A plugin's picture where the reader that prepares an emoji or a sticker
/// takes one: a file, as a person's own picker hands it over, removed as soon
/// as it's read.
#[cfg(feature = "discord")]
fn with_brought_picture<T>(
    image: &[u8],
    read: impl FnOnce(&Path) -> Result<T, String>,
) -> Result<T, String> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!(
        "icebreak-plugin-{}-{}.{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed),
        // The reader makes the picture's name part of what it says when it
        // refuses one, so the name says what the picture is.
        match image {
            [0x89, b'P', b'N', b'G', ..] => "png",
            [b'G', b'I', b'F', ..] => "gif",
            [0xff, 0xd8, ..] => "jpg",
            [
                b'R',
                b'I',
                b'F',
                b'F',
                _,
                _,
                _,
                _,
                b'W',
                b'E',
                b'B',
                b'P',
                ..,
            ] => "webp",
            _ => "img",
        }
    ));
    std::fs::write(&path, image)
        .map_err(|error| format!("could not read that picture: {error}"))?;
    let read = read(&path);
    let _ = std::fs::remove_file(&path);
    read
}

/// A call the application carried out, from what it came to.
fn answered(outcome: Result<Vec<AppEffect>, String>) -> (Vec<AppEffect>, HostReturn) {
    match outcome {
        Ok(effects) => (effects, HostReturn::Ok(serde_json::Value::Bool(true))),
        Err(message) => (Vec::new(), HostReturn::Error { message }),
    }
}

/// The answer to a plugin that named something this account can't see.
fn not_listed(place: &str) -> HostReturn {
    HostReturn::Error {
        message: format!("{place} isn't a conversation or server this account can see"),
    }
}

/// The name a renamed upload goes under: the last part of what the chain
/// answered, so a plugin can't send a file called `../../x`, and the file's own
/// name when what it answered has no usable part.
fn upload_name(answered: &str, fallback: &str) -> String {
    let last = answered
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .trim();
    if last.is_empty() || last == "." || last == ".." || last.chars().any(char::is_control) {
        return fallback.to_owned();
    }
    // A name is bytes on every filesystem Icebreak writes to, and one answer is
    // one frame: a plugin can't hand over a name no file can have.
    let mut end = last.len().min(255);
    while end > 0 && !last.is_char_boundary(end) {
        end -= 1;
    }
    last[..end].to_owned()
}

/// The area's traits.
pub mod traits {
    pub use super::{
        PluginsAccountActions, PluginsActions, PluginsCallsActions, PluginsComposeActions,
        PluginsEventsActions, PluginsGlueActions, PluginsGlueQueries, PluginsMoreActions,
        PluginsMoreQueries, PluginsPageActions, PluginsPageQueries, PluginsQueries,
        PluginsSafeActions,
    };
}

/// What the plugins' behaviour may call: the traits of every area below it and its own.
pub mod prelude {
    pub use super::traits::*;
    pub use icebreak_app_account::traits::*;
    pub use icebreak_app_admin::traits::*;
    pub use icebreak_app_conversation::traits::*;
}
