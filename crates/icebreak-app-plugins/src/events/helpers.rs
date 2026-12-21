//! The taps that compare a list against what a plugin last heard.

use super::*;
pub(super) trait PluginsEventsHelpers {
    /// A decoration is drawn in its row, and what it hides is left out of it,
    /// which the interface lays out and measures with the timeline: a new
    /// timeline `Arc`, holding the same messages, is what tells it to look at
    /// its rows again, and only the rows whose decorations moved (drawn,
    /// changed, or gone with their plugin) are laid out anew. The messages
    /// taken are the slots' whole list, so it never grows.
    fn plugins_rows_moved(&mut self);
    /// Tells the plugins with `relationships.read` who became a friend, who
    /// stopped being one, and which friend requests came and went: the
    /// friends list and the requests Icebreak keeps, compared when either
    /// changes. The first read after a plugin starts listening says nothing,
    /// as the member list's does.
    fn plugins_relationships(&mut self);
    /// Tells the plugins with `servers.read` which Discord servers the
    /// account joined and which left its list, and which group DMs went: the
    /// lists compared when they change, and only while Discord is online, so
    /// signing in, a reconnect or an outage (which keeps a server listed as
    /// unavailable) says nothing. The first read after a plugin starts
    /// listening says nothing either.
    fn plugins_places(&mut self);
    /// Puts how plugins say people look on every surface that shows a person:
    /// the timeline's authors and mentions, the member list, the voice list
    /// and the typing strip. The people on screen are asked about first (a
    /// fresh answer costs nothing), and only rows a plugin changed are
    /// copied. What Icebreak made is kept beside, so an answer that goes puts
    /// Icebreak's own back.
    fn plugins_dress(&mut self);
    /// Tells the plugins with `people.read` that subscribed to `presence` when a
    /// friend's presence moved, wherever they are and whatever is on screen:
    /// the friends list Icebreak keeps from Discord's presences, compared when
    /// the people lists change. The event has no room, and `"friend": true`.
    /// The first read after a plugin starts listening says nothing.
    fn plugins_friend_presence(&mut self);
    /// Tells the plugins with `activity.read` when the game Icebreak sees this
    /// account playing starts and stops: one changing to another is a stop and
    /// a start. The first read after a plugin starts listening says nothing.
    fn plugins_game(&mut self);
    /// Finds the messages plugins sent among the account's own in the open
    /// room, and says under each which plugin sent it. A send nobody has seen
    /// arrive in ten minutes is let go.
    fn plugins_attribute_sent(&mut self);
    /// Whether an enabled plugin subscribed to `kind`: checked before an
    /// event's payload is built, so a kind nobody listens to costs no JSON.
    fn plugins_want(&self, kind: EventKind) -> bool;
}

impl PluginsEventsHelpers for Application {
    fn plugins_rows_moved(&mut self) {
        let Some(slots) = self.state.plugin_slots.as_mut() else {
            return;
        };
        let moved = slots.take_decorated();
        if moved.is_empty() {
            return;
        }
        let moved: std::collections::HashSet<&str> = moved.iter().map(String::as_str).collect();
        if self
            .state
            .messages
            .iter()
            .any(|shown| moved.contains(shown.item.as_str()))
        {
            self.state.messages = Arc::new(self.state.messages.as_ref().clone());
        }
    }

    fn plugins_relationships(&mut self) {
        use icebreak_app_state::plugins::presence::{RelationshipChange, Relationships};
        let at = self.state.people_changes;
        if self
            .plugin_relationships
            .as_ref()
            .is_some_and(|kept| kept.at == at)
        {
            return;
        }
        let now = Relationships::read(
            at,
            &self.state.discord().friend_ids,
            &self.state.discord().friend_requests,
            &self.state.discord().friends,
        );
        let Some(before) = self.plugin_relationships.replace(now.clone()) else {
            return;
        };
        let network = icebreak_plugin_api::event::Network::new("discord");
        for change in before.changes(&now) {
            let named = |person: &str| now.name_of(&before, person).map(str::to_owned);
            let (kind, person, payload) = match change {
                RelationshipChange::Added(person) => (
                    EventKind::RelationshipAdd,
                    person.clone(),
                    serde_json::json!({ "person": person, "name": named(&person) }),
                ),
                RelationshipChange::Removed { person, was } => (
                    EventKind::RelationshipRemove,
                    person.clone(),
                    serde_json::json!({ "person": person, "was": was, "name": named(&person) }),
                ),
                RelationshipChange::Requested { person, incoming } => (
                    EventKind::RelationshipRequest,
                    person.clone(),
                    serde_json::json!({ "person": person, "incoming": incoming, "name": named(&person) }),
                ),
            };
            self.plugins_observe(envelope(
                kind,
                network.clone(),
                None,
                Some(person),
                false,
                payload,
            ));
        }
    }

    fn plugins_places(&mut self) {
        use icebreak_app_state::plugins::presence::{PlaceChange, Places};
        if !self.state.discord().online {
            self.plugin_places = None;
            return;
        }
        let at = self.state.list_changes;
        if self
            .plugin_places
            .as_ref()
            .is_some_and(|kept| kept.at == at)
        {
            return;
        }
        let now = Places::read(at, &self.state.servers, &self.state.rooms);
        let Some(before) = self.plugin_places.replace(now.clone()) else {
            return;
        };
        let network = icebreak_plugin_api::event::Network::new("discord");
        for change in before.changes(&now) {
            let (kind, room, payload) = match change {
                // The server as `servers.list` and `room_selected` name it.
                PlaceChange::ServerJoined { id, name } => (
                    EventKind::ServerJoin,
                    None,
                    serde_json::json!({
                        "server": icebreak_plugin_api::shapes::server(&id),
                        "name": name,
                    }),
                ),
                PlaceChange::ServerRemoved { id, name } => (
                    EventKind::ServerRemove,
                    None,
                    serde_json::json!({
                        "server": icebreak_plugin_api::shapes::server(&id),
                        "name": name,
                    }),
                ),
                PlaceChange::GroupRemoved { id, name } => (
                    EventKind::GroupDmRemove,
                    Some(id.clone()),
                    serde_json::json!({ "room": id, "name": name }),
                ),
            };
            self.plugins_observe(envelope(kind, network.clone(), room, None, true, payload));
        }
    }

    fn plugins_dress(&mut self) {
        let identifies = self
            .state
            .plugins
            .as_ref()
            .is_some_and(|plugins| plugins.identifies());
        let members_now = self
            .state
            .members
            .as_ref()
            .and_then(|members| members.as_ref().ok())
            .cloned();
        if !identifies {
            // Nothing dresses anyone: what is shown dressed goes back.
            if let Some(kept) = self.plugin_dress.take() {
                if Arc::ptr_eq(&self.state.messages, &kept.messages_shown) {
                    self.state.messages = kept.messages_made;
                }
                if let (Some(shown), Some(now), Some(made)) =
                    (&kept.members_shown, &members_now, kept.members_made)
                    && Arc::ptr_eq(shown, now)
                {
                    self.state.members = Some(Ok(made));
                }
            }
            return;
        }
        let changes = self
            .state
            .plugins
            .as_ref()
            .map_or(0, |plugins| plugins.identity_changes());
        let kept = self.plugin_dress.take().unwrap_or_default();
        let messages_new = !Arc::ptr_eq(&self.state.messages, &kept.messages_shown);
        let members_new = match (&members_now, &kept.members_shown) {
            (Some(now), Some(shown)) => !Arc::ptr_eq(now, shown),
            (None, None) => false,
            _ => true,
        };
        let messages_made = if messages_new {
            Arc::clone(&self.state.messages)
        } else {
            kept.messages_made
        };
        let members_made = if members_new {
            members_now.clone()
        } else {
            kept.members_made
        };
        let server = self.state.selected.as_deref().and_then(plugin_server);
        // The people on screen are asked about: a person with a fresh answer
        // costs a lookup. After a refresh, all of them again.
        let reask = std::mem::take(&mut self.plugin_identity_reask);
        if messages_new || members_new || reask {
            let me = self.state.discord().user.clone();
            let mut asked: std::collections::HashSet<String> = std::collections::HashSet::new();
            let mut requests = Vec::new();
            for message in messages_made.iter().rev().take(60) {
                let Some(person) = ids::sender_of(&message.sender) else {
                    continue;
                };
                if person.is_empty() || !asked.insert(person.to_owned()) {
                    continue;
                }
                requests.push(icebreak_plugin_api::identity::IdentityRequest {
                    person: person.to_owned(),
                    server: server.clone(),
                    name: message.author.clone(),
                    username: None,
                    own: me.as_deref() == Some(person),
                });
            }
            for member in members_made
                .iter()
                .flat_map(|members| members.iter())
                .take(200)
            {
                if !asked.insert(member.id.clone()) {
                    continue;
                }
                requests.push(icebreak_plugin_api::identity::IdentityRequest {
                    person: member.id.clone(),
                    server: server.clone(),
                    name: member.name.clone(),
                    username: member.username.clone(),
                    own: me.as_deref() == Some(member.id.as_str()),
                });
            }
            if let Some(plugins) = self.state.plugins.as_mut() {
                for request in requests {
                    plugins.ask_identity(request);
                }
            }
        }
        let Some(plugins) = self.state.plugins.as_ref() else {
            return;
        };
        let look = |person: &str| plugins.identity_of(person, server.as_deref());
        let redress = messages_new || members_new || changes != kept.changes;
        let messages_shown = if redress {
            let mut changed = false;
            let dressed: Vec<Arc<icebreak_model::chat::ChatMessage>> = messages_made
                .iter()
                .map(
                    |message| match icebreak_app_state::plugins::dress::message(message, &look) {
                        Some(dressed) => {
                            changed = true;
                            Arc::new(dressed)
                        }
                        None => Arc::clone(message),
                    },
                )
                .collect();
            if changed {
                Arc::new(dressed)
            } else {
                Arc::clone(&messages_made)
            }
        } else {
            kept.messages_shown
        };
        let members_shown = if redress {
            members_made.as_ref().map(|members| {
                let mut changed = false;
                let dressed: Vec<icebreak_model::chat::ChatMember> = members
                    .iter()
                    .map(
                        |member| match icebreak_app_state::plugins::dress::member(member, &look) {
                            Some(dressed) => {
                                changed = true;
                                dressed
                            }
                            None => member.clone(),
                        },
                    )
                    .collect();
                if changed {
                    Arc::new(dressed)
                } else {
                    Arc::clone(members)
                }
            })
        } else {
            kept.members_shown
        };
        // The voice list and the typing strip are made again by every change
        // Icebreak hears, so they are dressed where they stand.
        for person in &mut self.state.voice.participants {
            if let Some(name) = look(&person.person).and_then(|identity| {
                identity
                    .at(icebreak_plugin_api::identity::IdentityPlace::Voice)
                    .display_name
            }) {
                person.user = name;
            }
        }
        if let (Some(room), Some(members)) = (self.state.selected.clone(), members_made.as_ref())
            && let Some(typing) = self.state.typing.get_mut(&room)
        {
            for name in typing.iter_mut() {
                let renamed = members
                    .iter()
                    .find(|member| member.name == *name)
                    .and_then(|member| look(&member.id))
                    .and_then(|identity| {
                        identity
                            .at(icebreak_plugin_api::identity::IdentityPlace::Typing)
                            .display_name
                    });
                if let Some(renamed) = renamed {
                    *name = renamed;
                }
            }
        }
        if !Arc::ptr_eq(&self.state.messages, &messages_shown) {
            self.state.messages = Arc::clone(&messages_shown);
        }
        if let (Some(shown), Some(now)) = (&members_shown, &members_now)
            && !Arc::ptr_eq(shown, now)
        {
            self.state.members = Some(Ok(Arc::clone(shown)));
        }
        self.plugin_dress = Some(super::Dressed {
            changes,
            messages_made,
            messages_shown,
            members_made,
            members_shown,
        });
    }

    fn plugins_friend_presence(&mut self) {
        let at = self.state.people_changes;
        if self
            .plugin_friend_presences
            .as_ref()
            .is_some_and(|(kept, _)| *kept == at)
        {
            return;
        }
        let now: std::collections::BTreeMap<String, &'static str> = self
            .state
            .discord()
            .friends
            .iter()
            .map(|friend| {
                let presence = friend
                    .presence
                    .unwrap_or(icebreak_model::chat::Presence::Offline);
                (
                    friend.id.clone(),
                    icebreak_app_state::plugins::presence::name(presence),
                )
            })
            .collect();
        let Some((_, before)) = self.plugin_friend_presences.replace((at, now.clone())) else {
            return;
        };
        let network = icebreak_plugin_api::event::Network::new("discord");
        for (person, presence) in &now {
            if before.get(person) == Some(presence) || !before.contains_key(person) {
                continue;
            }
            let name = self
                .state
                .discord()
                .friends
                .iter()
                .find(|friend| friend.id == *person)
                .map(|friend| friend.name.clone());
            self.plugins_observe(envelope(
                EventKind::Presence,
                network.clone(),
                None,
                Some(person.clone()),
                false,
                serde_json::json!({ "person": person, "presence": presence, "name": name, "friend": true }),
            ));
        }
    }

    fn plugins_game(&mut self) {
        let playing = self.state.discord().playing.as_ref();
        let now = playing.map(|playing| playing.name.clone());
        let Some(before) = self.plugin_game.replace(now.clone()) else {
            return;
        };
        if before == now {
            return;
        }
        let network = icebreak_plugin_api::event::Network::new("discord");
        if let Some(name) = before {
            self.plugins_observe(envelope(
                EventKind::GameStop,
                network.clone(),
                None,
                None,
                true,
                serde_json::json!({ "name": name }),
            ));
        }
        if let Some(name) = now {
            let started = self
                .state
                .discord()
                .playing
                .as_ref()
                .and_then(|playing| playing.started_ms);
            self.plugins_observe(envelope(
                EventKind::GameStart,
                network,
                None,
                None,
                true,
                serde_json::json!({ "name": name, "started_ms": started }),
            ));
        }
    }

    fn plugins_attribute_sent(&mut self) {
        let now = icebreak_text::clock::now_ms();
        self.plugin_sent_pending
            .retain(|(_, _, _, at)| now.saturating_sub(*at) < 10 * 60 * 1000);
        let Some(room) = self.state.selected.clone() else {
            return;
        };
        let mut found = false;
        let messages = Arc::clone(&self.state.messages);
        for message in messages.iter().rev().take(50) {
            if !message.own || self.state.plugin_sent_by.contains_key(&message.item) {
                continue;
            }
            let Some(at) = self
                .plugin_sent_pending
                .iter()
                .position(|(sent_in, body, _, _)| *sent_in == room && *body == message.body)
            else {
                continue;
            };
            let (_, _, name, _) = self.plugin_sent_pending.remove(at);
            self.state.plugin_sent_by.insert(message.item.clone(), name);
            found = true;
        }
        if found {
            // The rows that now say who sent them are laid out again.
            self.state.messages = Arc::new(self.state.messages.as_ref().clone());
        }
    }

    fn plugins_want(&self, kind: EventKind) -> bool {
        self.plugins_on()
            && self
                .state
                .plugins
                .as_ref()
                .is_some_and(|plugins| plugins.subscribes(kind))
    }
}
