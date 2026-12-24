//! What the plugin system's guests read from, and the taps on the application's own state.

use super::*;

#[doc(hidden)]
pub trait PluginsEventsWorld {
    /// Hands the plugin system what a guest's reads answer from, when it has
    /// changed: the account, the lists, the open room's timeline and members.
    ///
    /// This runs on every event and every action, so each part compares
    /// against what the world already holds and publishes nothing when nothing
    /// moved. The timeline and the member list are `Arc`s the application
    /// already shares, so publishing one is a count rather than a copy, and
    /// with no plugin enabled this is one check of the registry.
    fn plugins_sync_world(&mut self);
    /// Everything of a plugin's the host holds, gone at once: what it drew in
    /// its slots (toasts, notices and dialogs among them), its marks, cards and
    /// badges, its overlay and what it put in the title, its recording,
    /// pictures, identities and activity, and the questions it put to the
    /// person (an access request, a sign-in, a link to open). Called wherever
    /// a plugin stops: turned off, uninstalled, suspended, or the store moved
    /// under it. A plugin turned on again starts fresh.
    fn plugins_forget(&mut self, plugin: &PluginId) -> Vec<AppEffect>;
    /// The timeline as Icebreak made it, before plugins dressed anyone.
    fn messages_made(&self) -> &Arc<Vec<Arc<icebreak_model::chat::ChatMessage>>>;
    /// The member list as Icebreak made it, before plugins dressed anyone.
    fn members_made(&self) -> Option<&Arc<Vec<icebreak_model::chat::ChatMember>>>;
    /// Tells the plugins with `drafts.read` that subscribed to
    /// `composer_change` what a composer holds now, coalesced like typing:
    /// nothing is built while none listens.
    fn plugins_composer(&mut self, room: &str, text: &str);
    /// Hands one event to the plugins that subscribed to it. The bridge
    /// applies each subscription's filter and writes the payload once, so a
    /// tap only has to say what happened.
    fn plugins_observe(&mut self, envelope: EventEnvelope);
    /// A profile opened, as a card or full, or beside a DM: the plugins with
    /// `people.read` are told whose, once each time it opens, with the server
    /// it shows them in, so they draw `profile.badges` and `profile.section`
    /// for that person.
    fn plugins_profile_open(&mut self);
    /// Nobody has used Icebreak since `since` (Unix milliseconds), or someone
    /// is using it again: the plugins with `presence.write` hear
    /// `idle_change` as Discord is told.
    fn plugins_idle_change(&mut self, since: Option<u64>);
    /// The window gained or lost focus, which is the only sign a plugin gets
    /// that the person is there.
    fn plugins_focus(&mut self, focused: bool);
    /// How long this start took, once a session, for the plugins with
    /// `app.timing`: sent when Discord's gateway first says the account is
    /// online, and, for a plugin turned on later, never again this session.
    /// Nothing in it is about a person.
    fn plugins_startup_timing(&mut self);
    /// The account signed in and its lists are here, so the calls that read
    /// them can answer.
    fn plugins_account_ready(&mut self, account: &str, trusted: bool);
}
impl PluginsEventsWorld for Application {
    fn plugins_sync_world(&mut self) {
        // The plugin system is allowed whenever the feature is in and
        // `--no-plugins` wasn't passed, with or without a plugin, so the
        // `Option` alone let this compare four locked parts of the world after
        // every keystroke with nothing installed. Nothing reads the world
        // while no plugin is on; the lists' generation is what makes the
        // first sync after one is enabled publish everything.
        if !self.plugins_on() {
            return;
        }
        self.plugins_profile_open();
        self.plugins_beside_change();
        self.plugins_beside_focus();
        self.plugins_voice_moves();
        self.plugins_folders_change();
        if !self.plugin_sent_pending.is_empty() {
            self.plugins_attribute_sent();
        }
        let Some(plugins) = self.state.plugins.as_ref() else {
            return;
        };
        let world = plugins.world();
        // Presence is opt-in and coalesced, so it is asked once here: while no
        // plugin wants it there is nothing to compare, nothing kept, and the
        // room, the member list and the account stay where they are rather than
        // being cloned out of the borrow below.
        let wants_presence = plugins.subscribes(EventKind::Presence);
        let wants_roster =
            plugins.subscribes(EventKind::MemberJoin) || plugins.subscribes(EventKind::MemberLeave);
        let wants_places = plugins.subscribes(EventKind::ServerJoin)
            || plugins.subscribes(EventKind::ServerRemove)
            || plugins.subscribes(EventKind::GroupDmRemove);
        let wants_game =
            plugins.subscribes(EventKind::GameStart) || plugins.subscribes(EventKind::GameStop);
        let state = &self.state;
        let account = state.discord().user.as_deref().or_else(|| {
            state
                .primary()
                .signed_in
                .as_deref()
                .filter(|account| *account != OLD_ACCOUNT)
        });
        world.publish_account(
            account,
            state.discord().name.as_deref(),
            state.discord().username.as_deref(),
            state.discord().avatar.as_deref(),
            state.discord().status.as_deref(),
            state.primary().trusted,
        );
        if world.lists() != Some(state.list_changes) {
            world.publish_lists(
                state.list_changes,
                state
                    .rooms
                    .iter()
                    .map(|room| {
                        icebreak_app_state::plugins::world::room_view(
                            room,
                            state.discord().user.as_deref(),
                            &state.folded_categories,
                        )
                    })
                    .collect(),
            );
        }
        world.publish_selected(state.selected.as_deref());
        if world.friends_at() != Some(state.people_changes) {
            world.publish_friends(
                state.people_changes,
                state
                    .discord()
                    .friends
                    .iter()
                    .map(|friend| icebreak_plugin_api::event::PersonView {
                        id: friend.id.clone(),
                        name: friend.name.clone(),
                        display_name: friend.nickname.clone(),
                        own: false,
                        bot: false,
                        avatar: icebreak_app_state::plugins::world::web_avatar(
                            friend.avatar.as_deref(),
                        ),
                    })
                    .collect(),
            );
        }
        // The call is published as it changes, by the voice tap; this is the
        // first sync after a plugin was turned on in the middle of one.
        if !world.voice_published() {
            world.publish_voice(icebreak_app_state::plugins::world::voice_view(&state.voice));
        }
        if let Some(room) = state.selected.as_deref() {
            // A plugin reads people as Icebreak made them, not as plugins
            // dressed them.
            let made = self.plugin_dress.as_ref();
            let messages = made
                .filter(|kept| Arc::ptr_eq(&kept.messages_shown, &state.messages))
                .map_or(&state.messages, |kept| &kept.messages_made);
            world.publish_timeline(room, messages);
            if let Some(Ok(members)) = &state.members {
                let members = made
                    .filter(|kept| {
                        kept.members_shown
                            .as_ref()
                            .is_some_and(|shown| Arc::ptr_eq(shown, members))
                    })
                    .and_then(|kept| kept.members_made.as_ref())
                    .unwrap_or(members);
                world.publish_members(room, members);
            }
        }
        if plugins.subscribes(EventKind::RelationshipAdd)
            || plugins.subscribes(EventKind::RelationshipRemove)
            || plugins.subscribes(EventKind::RelationshipRequest)
        {
            self.plugins_relationships();
        } else {
            self.plugin_relationships = None;
        }
        if wants_places {
            self.plugins_places();
        } else {
            self.plugin_places = None;
        }
        if wants_game {
            self.plugins_game();
        } else {
            self.plugin_game = None;
        }
        if wants_presence {
            self.plugins_friend_presence();
        } else {
            self.plugin_friend_presences = None;
        }
        self.plugins_dress();
        if !wants_presence && !wants_roster {
            // Nobody wants presence: nothing is compared, nothing is kept, and
            // the room, the member list and the account stay where they are
            // rather than being cloned out of the borrow below. What the last
            // list said is still there, and a plugin that subscribes now is
            // told the difference against the list in front of it, which is
            // what it would have been told had it been listening all along.
            return;
        }
        // The room and its members, out of the borrow above: the tap below has
        // to ask the plugin system, which the borrow holds.
        let members = self
            .state
            .members
            .as_ref()
            .and_then(|members| members.as_ref().ok())
            .cloned();
        let room = self.state.selected.clone();
        let account = plugin_account(&self.state);
        if wants_roster {
            self.plugins_roster(room.clone(), members.clone(), account.clone());
        }
        if wants_presence {
            self.plugins_presence(room, members, account);
        }
    }

    fn plugins_forget(&mut self, plugin: &PluginId) -> Vec<AppEffect> {
        if let Some(plugins) = self.state.plugins.as_mut() {
            plugins.web_pictures.forget(plugin.as_str());
        }
        // A plugin that stopped draws no overlay, and records nothing.
        let overlay = self.state.plugin_overlays.remove(plugin.as_str()).is_some();
        let _ = self.plugins_recording_ended(plugin);
        // Nor do its sounds play on, and what it loaded is let go.
        icebreak_app_state::plugins::audio::forget(plugin.as_str());
        // A plugin that stopped adds nothing to the title any more.
        if self
            .state
            .plugin_title
            .as_ref()
            .is_some_and(|shown| shown.plugin == *plugin)
        {
            self.state.plugin_title = None;
        }
        // Nor does it keep a question open that only it can be answered by,
        // a sound line, a rate warning or an agent's banner.
        let state = &mut self.state;
        if state
            .plugin_consent
            .as_ref()
            .is_some_and(|ask| ask.plugin == *plugin)
        {
            state.plugin_consent = None;
        }
        if state
            .plugin_powerful
            .as_ref()
            .is_some_and(|ask| ask.plugin == *plugin)
        {
            state.plugin_powerful = None;
        }
        if state
            .plugin_sign_in
            .as_ref()
            .is_some_and(|ask| ask.plugin == *plugin)
        {
            state.plugin_sign_in = None;
        }
        if state
            .plugin_agent
            .as_ref()
            .is_some_and(|shown| shown.plugin == *plugin)
        {
            state.plugin_agent = None;
        }
        if state
            .plugin_switcher
            .as_ref()
            .is_some_and(|shown| shown.plugin == *plugin)
        {
            state.plugin_switcher = None;
        }
        if state
            .plugin_playing
            .as_ref()
            .is_some_and(|shown| shown.plugin == *plugin)
        {
            state.plugin_playing = None;
        }
        if state
            .plugin_rate_warning
            .as_ref()
            .is_some_and(|shown| shown.plugin == *plugin)
        {
            state.plugin_rate_warning = None;
        }
        let gone = self
            .state
            .plugin_slots
            .as_mut()
            .is_some_and(|slots| slots.forget(plugin.as_ref()));
        // What it hid or drew on rows goes with it.
        self.plugins_rows_moved();
        let identities = self
            .state
            .plugins
            .as_mut()
            .is_some_and(|plugins| plugins.forget_identities());
        let mut effects = redraw_if(gone || identities);
        // The window draws the overlay layer from what is kept, so it is told
        // it moved, or the last frame stays on the screen.
        if overlay {
            effects.push(AppEffect::Plugin(Effect::Overlay));
        }
        effects.extend(self.plugins_interface_moved());
        // A plugin that stopped shows no activity on the account.
        effects.extend(self.plugins_activity_gone(plugin));
        effects
    }

    fn messages_made(&self) -> &Arc<Vec<Arc<icebreak_model::chat::ChatMessage>>> {
        self.plugin_dress
            .as_ref()
            .filter(|kept| Arc::ptr_eq(&kept.messages_shown, &self.state.messages))
            .map_or(&self.state.messages, |kept| &kept.messages_made)
    }

    fn members_made(&self) -> Option<&Arc<Vec<icebreak_model::chat::ChatMember>>> {
        let now = self
            .state
            .members
            .as_ref()
            .and_then(|members| members.as_ref().ok())?;
        Some(
            self.plugin_dress
                .as_ref()
                .filter(|kept| {
                    kept.members_shown
                        .as_ref()
                        .is_some_and(|shown| Arc::ptr_eq(shown, now))
                })
                .and_then(|kept| kept.members_made.as_ref())
                .unwrap_or(now),
        )
    }

    fn plugins_composer(&mut self, room: &str, text: &str) {
        if !self.plugins_want(EventKind::ComposerChange) {
            return;
        }
        let network = plugin_network(Network::of(room));
        self.plugins_observe(envelope(
            EventKind::ComposerChange,
            network,
            Some(room.to_owned()),
            None,
            true,
            serde_json::json!({ "room": room, "text": text }),
        ));
    }

    fn plugins_observe(&mut self, mut envelope: EventEnvelope) {
        if self.state.plugins.is_none() {
            return;
        }
        if !self
            .state
            .plugins
            .as_ref()
            .is_some_and(|plugins| plugins.subscribes(envelope.kind))
        {
            return;
        }
        // The room's name as the sidebar shows it, so a plugin that logs or
        // notifies needs no `rooms.get` for it.
        if let (Some(room), serde_json::Value::Object(payload)) =
            (envelope.room.as_deref(), &mut envelope.payload)
            && !payload.contains_key("room_name")
            && let Some(listed) = self.state.rooms.iter().find(|listed| listed.id == room)
        {
            payload.insert(
                "room_name".to_owned(),
                serde_json::Value::String(listed.name.clone()),
            );
        }
        if let Some(plugins) = self.state.plugins.as_mut() {
            plugins.observe(envelope);
        }
    }

    fn plugins_profile_open(&mut self) {
        if self.state.profile.is_none()
            && self.state.panel_profile.is_none()
            && self.plugin_profiles_told.is_empty()
        {
            return;
        }
        let current_ids = [
            self.state
                .profile
                .as_ref()
                .map(|view| view.profile.id.as_str()),
            self.state
                .panel_profile
                .as_ref()
                .map(|view| view.profile.id.as_str()),
        ];
        if current_ids
            .into_iter()
            .flatten()
            .eq(self.plugin_profiles_told.iter().map(String::as_str))
        {
            return;
        }
        let open: Vec<(String, bool, bool)> = [
            (&self.state.profile, false),
            (&self.state.panel_profile, true),
        ]
        .into_iter()
        .filter_map(|(view, panel)| {
            view.as_ref()
                .map(|view| (view.profile.id.clone(), view.large, panel))
        })
        .collect();
        let ids: Vec<String> = open.iter().map(|(id, ..)| id.clone()).collect();
        let told = std::mem::replace(&mut self.plugin_profiles_told, ids);
        if !self.plugins_want(EventKind::ProfileOpen) {
            return;
        }
        let selected = self.state.selected.clone();
        let server = selected
            .as_deref()
            .and_then(ids::split_room)
            .map(|(guild, _)| guild.to_owned())
            .filter(|guild| guild != ids::DM);
        let network = self.on_screen_network();
        for (person, large, panel) in open {
            if told.contains(&person) {
                continue;
            }
            let payload = serde_json::json!({
                "person": person,
                "server": if panel { None } else { server.clone() },
                "large": large,
                "beside_dm": panel,
            });
            self.plugins_observe(envelope(
                EventKind::ProfileOpen,
                network.clone(),
                selected.clone(),
                None,
                false,
                payload,
            ));
        }
    }

    fn plugins_idle_change(&mut self, since: Option<u64>) {
        if !self.plugins_want(EventKind::IdleChange) {
            return;
        }
        let payload = serde_json::json!({
            "idle": since.is_some(),
            "since_ms": since,
        });
        let event = envelope(
            EventKind::IdleChange,
            icebreak_plugin_api::event::Network::new("discord"),
            None,
            None,
            true,
            payload,
        );
        self.plugins_observe(event);
    }

    fn plugins_focus(&mut self, focused: bool) {
        if !self.plugins_want(EventKind::AppFocus) {
            return;
        }
        self.plugins_observe(envelope(
            EventKind::AppFocus,
            self.on_screen_network(),
            self.state.selected.clone(),
            None,
            false,
            serde_json::json!({ "focused": focused }),
        ));
    }

    fn plugins_startup_timing(&mut self) {
        if self.plugin_timing_sent || !self.plugins_want(EventKind::StartupTiming) {
            return;
        }
        self.plugin_timing_sent = true;
        let timing = icebreak_app_state::startup::timing();
        self.plugins_observe(envelope(
            EventKind::StartupTiming,
            self.on_screen_network(),
            None,
            None,
            false,
            serde_json::json!({
                "window_ms": timing.window_ms,
                "ready_ms": timing.ready_ms,
            }),
        ));
    }

    fn plugins_account_ready(&mut self, account: &str, trusted: bool) {
        // A Discord sign-in says `Discord` before Discord has said whose
        // account it is: the event waits for the account's own id.
        let account = match self.state.discord().user.clone() {
            Some(user) if account == OLD_ACCOUNT => user,
            None if account == OLD_ACCOUNT => {
                self.plugin_account_waiting = Some(trusted);
                return;
            }
            _ => account.to_owned(),
        };
        let account = account.as_str();
        if !self.plugins_want(EventKind::AccountReady) {
            return;
        }
        self.plugins_observe(envelope(
            EventKind::AccountReady,
            self.on_screen_network(),
            None,
            Some(account.to_owned()),
            true,
            serde_json::json!({ "account": account, "trusted": trusted }),
        ));
    }
}
