//! What every tap asks first, and what a change of plugins does.

use super::*;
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
        scope: icebreak_plugins_store::scopes::Scope,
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
            .map(icebreak_plugins_store::registry::Subscriptions::bit)
            .fold(0, |mask, bit| mask | bit)
    }

    fn plugins_set_scope(
        &mut self,
        plugin: PluginId,
        scope: icebreak_plugins_store::scopes::Scope,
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
            icebreak_plugins_store::grants::Lasts::Stored
        } else {
            icebreak_plugins_store::grants::Lasts::Session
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
                    self.state
                        .primary()
                        .signed_in
                        .as_deref()
                        .unwrap_or_default(),
                ))
            },
            |room| plugin_network(Network::of(room)),
        )
    }
}
