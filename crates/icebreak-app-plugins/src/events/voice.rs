//! Calls, voice and the layout of the window, told to the plugins that subscribed.

use super::*;

#[doc(hidden)]
pub trait PluginsEventsVoice {
    /// A DM's or group DM's call started ringing this account: the plugins
    /// with `voice.read` are told the room and the caller, once per call,
    /// whether or not anything rings for it here.
    fn plugins_call_incoming(
        &mut self,
        room: String,
        caller: Option<(String, String)>,
        group: bool,
    );
    /// Who came into or left any voice channel or DM call the sidebar lists,
    /// not only the call this account is in, compared each time the lists
    /// change. The first lists after a plugin wants it say nothing, as the
    /// member list's first does.
    fn plugins_voice_moves(&mut self);
    /// The rail's server list changed, compared each time the lists change;
    /// the first look after a plugin wants it says nothing.
    fn plugins_folders_change(&mut self);
    /// What shows beside the conversation changed: a room opened there, a
    /// thread or a room in split view, or it closed. Told once a change.
    fn plugins_beside_change(&mut self);
    /// Typing moved into the composer of the room in split view, or out of
    /// it (`Action::BesideFocus`): told once a change, with the room.
    fn plugins_beside_focus(&mut self);
    /// A pane a plugin folds unrolled, folded, was pinned or unpinned
    /// (`Action::PaneFolded`): told as it happened.
    fn plugins_pane_fold(&mut self, pane: &str, open: bool, pinned: bool);
    /// The rail's open folders changed (`Action::OpenFolders`): each folder
    /// that opened or closed since `before` is told as `folder_toggle`, with
    /// its servers in the rail's order.
    fn plugins_folders_toggled(&mut self, before: &std::collections::BTreeSet<String>);
    /// The account opened a conversation, or the same one again to retry it.
    /// What the sidebar shows of it goes along, so a plugin can tell a DM from
    /// a channel without asking.
    fn plugins_room_selected(&mut self, room: &str);
    /// The call this account is in changed: it started, ended, muted, or
    /// someone joined or left it.
    ///
    /// Who is speaking changes many times a second and is `speaking`, its own
    /// coalesced event, so it isn't what this reports: the comparison below
    /// is what keeps a busy call from flooding a plugin.
    fn plugins_voice(
        &mut self,
        before: &icebreak_app_state::voice::State,
        after: &icebreak_app_state::voice::State,
    );
    /// Tells the plugins subscribed to `speaking` who started and who stopped,
    /// which is what `discord_audio` hears in the call's frames.
    ///
    /// One event per person who changed, gathered into one batch by the bridge:
    /// a room where four people talk is four events a quarter second, not four
    /// hundred. Nothing is built while nobody subscribed.
    fn plugins_speaking(
        &mut self,
        before: &icebreak_app_state::voice::State,
        after: &icebreak_app_state::voice::State,
    );
}
impl PluginsEventsVoice for Application {
    fn plugins_call_incoming(
        &mut self,
        room: String,
        caller: Option<(String, String)>,
        group: bool,
    ) {
        if !self.plugins_want(EventKind::CallIncoming) {
            return;
        }
        let (caller, caller_name) = caller.unwrap_or_default();
        let payload = serde_json::json!({
            "room": room,
            "caller": caller,
            "caller_name": caller_name,
            "group": group,
        });
        let event = envelope(
            EventKind::CallIncoming,
            icebreak_plugin_api::event::Network::Discord,
            Some(room),
            Some(caller).filter(|caller| !caller.is_empty()),
            false,
            payload,
        );
        self.plugins_observe(event);
    }

    fn plugins_voice_moves(&mut self) {
        if self.plugin_voice_seen == Some(self.state.list_changes) {
            return;
        }
        if !self.plugins_want(EventKind::VoiceJoin) && !self.plugins_want(EventKind::VoiceLeave) {
            self.plugin_voice_seen = None;
            self.plugin_voice_told.clear();
            return;
        }
        let first = self.plugin_voice_seen.is_none();
        self.plugin_voice_seen = Some(self.state.list_changes);
        let mut now: std::collections::HashMap<String, Vec<(String, String)>> =
            std::collections::HashMap::new();
        for room in &self.state.rooms {
            if !room.people.is_empty() {
                now.insert(
                    room.id.clone(),
                    room.people
                        .iter()
                        .map(|person| (person.id.clone(), person.name.clone()))
                        .collect(),
                );
            }
        }
        let before = std::mem::replace(&mut self.plugin_voice_told, now);
        if first {
            return;
        }
        let account = self.state.discord_user.clone();
        let mut envelopes = Vec::new();
        for (room, person, name) in voice_moves(&before, &self.plugin_voice_told) {
            let network = self
                .state
                .rooms
                .iter()
                .find(|listed| listed.id == room)
                .map_or(icebreak_plugin_api::event::Network::Discord, |listed| {
                    plugin_network(listed.network)
                });
            let own = account.as_deref() == Some(person.as_str());
            let (kind, payload) = match name {
                Some(name) => (
                    EventKind::VoiceJoin,
                    serde_json::json!({ "person": person, "name": name, "room": room }),
                ),
                None => (
                    EventKind::VoiceLeave,
                    serde_json::json!({ "person": person, "room": room }),
                ),
            };
            envelopes.push(envelope(
                kind,
                network,
                Some(room),
                Some(person),
                own,
                payload,
            ));
        }
        for event in envelopes {
            self.plugins_observe(event);
        }
    }

    fn plugins_folders_change(&mut self) {
        if self.plugin_folders_seen == Some(self.state.list_changes) {
            return;
        }
        if !self.plugins_want(EventKind::FoldersChange) {
            self.plugin_folders_seen = None;
            self.plugin_folders_told = None;
            return;
        }
        self.plugin_folders_seen = Some(self.state.list_changes);
        let entries = self.plugin_rail_entries();
        let before = self.plugin_folders_told.replace(entries.clone());
        if before.is_none() || before.as_ref() == Some(&entries) {
            return;
        }
        let payload = serde_json::json!({ "entries": entries });
        self.plugins_observe(envelope(
            EventKind::FoldersChange,
            icebreak_plugin_api::event::Network::Discord,
            None,
            None,
            false,
            payload,
        ));
    }

    fn plugins_beside_change(&mut self) {
        let now = self
            .state
            .aside
            .as_ref()
            .map(|aside| (aside.room.clone(), aside.split));
        if now == self.plugin_beside_told {
            return;
        }
        self.plugin_beside_told.clone_from(&now);
        if !self.plugins_want(EventKind::BesideChange) {
            return;
        }
        let network = self.on_screen_network();
        let (room, split) = now.map_or((None, false), |(room, split)| (Some(room), split));
        let payload = serde_json::json!({
            "room": room,
            "split": split,
            "open": self.state.selected,
        });
        self.plugins_observe(envelope(
            EventKind::BesideChange,
            network,
            room,
            None,
            false,
            payload,
        ));
    }

    fn plugins_beside_focus(&mut self) {
        let now = self.state.beside_focus;
        if now == self.plugin_beside_focus_told {
            return;
        }
        self.plugin_beside_focus_told = now;
        if !self.plugins_want(EventKind::BesideFocus) {
            return;
        }
        let room = self.state.aside.as_ref().map(|aside| aside.room.clone());
        let payload = serde_json::json!({ "beside": now, "room": room });
        let network = self.on_screen_network();
        self.plugins_observe(envelope(
            EventKind::BesideFocus,
            network,
            room,
            None,
            false,
            payload,
        ));
    }

    fn plugins_pane_fold(&mut self, pane: &str, open: bool, pinned: bool) {
        if !self.plugins_want(EventKind::PaneFold) {
            return;
        }
        let payload = serde_json::json!({ "pane": pane, "open": open, "pinned": pinned });
        let network = self.on_screen_network();
        self.plugins_observe(envelope(
            EventKind::PaneFold,
            network,
            None,
            None,
            false,
            payload,
        ));
    }

    fn plugins_folders_toggled(&mut self, before: &std::collections::BTreeSet<String>) {
        if !self.plugins_want(EventKind::FolderToggle) {
            return;
        }
        let toggled: Vec<(String, bool)> = before
            .symmetric_difference(&self.state.open_folders)
            .map(|folder| (folder.clone(), self.state.open_folders.contains(folder)))
            .collect();
        for (folder, open) in toggled {
            let servers: Vec<String> = self
                .state
                .servers
                .iter()
                .filter(|server| server.folder.as_ref().is_some_and(|held| held.id == folder))
                .map(|server| icebreak_plugin_api::shapes::server(&server.id).to_owned())
                .collect();
            let payload = serde_json::json!({
                "folder": folder,
                "open": open,
                "servers": servers,
            });
            self.plugins_observe(envelope(
                EventKind::FolderToggle,
                icebreak_plugin_api::event::Network::Discord,
                None,
                None,
                false,
                payload,
            ));
        }
    }

    fn plugins_room_selected(&mut self, room: &str) {
        if self.state.selected.as_deref() == Some(room)
            || !self.plugins_want(EventKind::RoomSelected)
        {
            return;
        }
        let Some(listed) = self.state.rooms.iter().find(|listed| listed.id == room) else {
            return;
        };
        let network = plugin_network(listed.network);
        let server = icebreak_app_state::discord::parse_room(&listed.id)
            .map(|(guild, _)| guild.to_owned())
            .filter(|guild| guild != icebreak_app_state::discord::DM_GUILD);
        let view = RoomView {
            network,
            server,
            ..icebreak_app_state::plugins::world::room_view(
                listed,
                self.state.discord_user.as_deref(),
                &self.state.folded_categories,
            )
        };
        self.plugins_observe(envelope(
            EventKind::RoomSelected,
            network,
            Some(listed.id.clone()),
            None,
            false,
            serde_json::to_value(view).unwrap_or_default(),
        ));
    }

    fn plugins_voice(
        &mut self,
        before: &icebreak_app_state::voice::State,
        after: &icebreak_app_state::voice::State,
    ) {
        if !self.plugins_on() {
            return;
        }
        // `voice.state` answers from the world, so the call is published
        // whether or not anyone subscribed to its changes.
        let view = icebreak_app_state::plugins::world::voice_view(after);
        if let Some(plugins) = self.state.plugins.as_ref() {
            plugins.world().publish_voice(view.clone());
        }
        // Speaking moves many times a second, so it is its own coalesced event
        // and is compared before the early return below: a call where only the
        // speaking changed is exactly the case this tap exists for.
        self.plugins_speaking(before, after);
        if !self.plugins_want(EventKind::VoiceState) {
            return;
        }
        let same_call = before.room == after.room
            && before.phase == after.phase
            && before.muted == after.muted
            && before.deafened == after.deafened
            && before.sharing.is_some() == after.sharing.is_some()
            && before.camera_phase == after.camera_phase
            && before.watching.len() == after.watching.len()
            && before
                .watching
                .iter()
                .map(|watching| &watching.user)
                .eq(after.watching.iter().map(|watching| &watching.user))
            && before.participants.len() == after.participants.len()
            && before
                .participants
                .iter()
                .zip(&after.participants)
                .all(|(was, now)| {
                    was.person == now.person
                        && was.muted == now.muted
                        && was.deafened == now.deafened
                        && was.server_muted == now.server_muted
                        && was.streaming == now.streaming
                        && was.video.is_some() == now.video.is_some()
                });
        if same_call {
            return;
        }
        // The call as `voice.state` answers it; a call that ended says so with
        // no room and nobody in it.
        let payload = match &view {
            Some(view) => serde_json::to_value(view).unwrap_or_default(),
            None => serde_json::json!({ "room": null, "people": [] }),
        };
        self.plugins_observe(envelope(
            EventKind::VoiceState,
            after.room.as_deref().map_or_else(
                || self.on_screen_network(),
                |room| plugin_network(Network::of(room)),
            ),
            after.room.clone(),
            None,
            false,
            payload,
        ));
    }

    fn plugins_speaking(
        &mut self,
        before: &icebreak_app_state::voice::State,
        after: &icebreak_app_state::voice::State,
    ) {
        let Some(plugins) = self.state.plugins.as_ref() else {
            return;
        };
        if !plugins.subscribes(EventKind::Speaking) {
            return;
        }
        let changes: Vec<(String, bool, bool)> = after
            .participants
            .iter()
            .filter_map(|person| {
                let was = before
                    .participants
                    .iter()
                    .find(|was| was.person == person.person);
                // A person who joined mid-sentence is a change: nothing said
                // they were silent before.
                let changed = was.is_none_or(|was| was.speaking != person.speaking);
                changed.then(|| (person.person.clone(), person.speaking, person.local))
            })
            .collect();
        if changes.is_empty() {
            return;
        }
        let network = after.room.as_deref().map_or_else(
            || self.on_screen_network(),
            |room| plugin_network(Network::of(room)),
        );
        let envelopes: Vec<EventEnvelope> = changes
            .into_iter()
            .map(|(person, speaking, own)| {
                envelope(
                    EventKind::Speaking,
                    network,
                    after.room.clone(),
                    Some(person.clone()),
                    own,
                    serde_json::json!({ "person": person, "speaking": speaking }),
                )
            })
            .collect();
        for event in envelopes {
            self.plugins_observe(event);
        }
    }
}
