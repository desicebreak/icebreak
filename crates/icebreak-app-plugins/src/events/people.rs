//! How plugins hear of people, and what they say about how people look.

use super::*;
use icebreak_model::chat::RoleTable;

#[doc(hidden)]
pub trait PluginsEventsPeople {
    /// Tells the plugins subscribed to `member_join` and `member_leave` who
    /// appeared in the open room's member list and who left it, one event per
    /// person, coalesced like presence.
    ///
    /// The list is the one Icebreak holds for the conversation on screen: in a
    /// DM, a group or a small server that is everyone in it, and in a large
    /// server it is the part of the list Discord has sent. The first list of a
    /// conversation says nothing, as presence's does.
    fn plugins_roster(
        &mut self,
        room: Option<String>,
        members: Option<Arc<Vec<icebreak_model::chat::ChatMember>>>,
        account: Option<String>,
    );
    /// Tells the plugins subscribed to `presence` who came online, went idle or
    /// left, one event per person whose presence moved.
    ///
    /// `presence` is opt-in and coalesced, so a member list that arrives with
    /// twenty changes is one batch: the bridge gathers a burst of them into a
    /// single call, the way it does typing. Nothing is built while nobody
    /// subscribed.
    fn plugins_presence(
        &mut self,
        room: Option<String>,
        members: Option<Arc<Vec<icebreak_model::chat::ChatMember>>>,
        account: Option<String>,
    );
    /// Asks the plugins that draw under messages what they draw under the rows
    /// on screen.
    ///
    /// Only the rows the person can see are asked about, and only when one of
    /// them draws: a channel with no such plugin costs one load of a flag.
    fn plugins_decorate_visible(&mut self, room: &str, items: &[String]);
    /// Applies what plugins say about how one person looks, asking for an
    /// answer when nothing fresh is kept for them.
    ///
    /// §17.2 asks for one answer per (person, server) used by every surface
    /// that shows that person. The profile card is the surface that hosts it
    /// today: the card a message, a member list, a DM or a friend opens. The
    /// answer changes how that card draws them, and nothing else.
    fn plugins_identify(&mut self, room: &str, profile: &mut icebreak_model::chat::Profile);
    /// A plugin answered about somebody: the surfaces on screen that show them
    /// are drawn again, and nothing else.
    fn plugins_identity_arrived(&mut self, person: &str, server: Option<&str>) -> Vec<AppEffect>;
    /// Asks the plugins that colour code blocks about the fences in the rows on
    /// screen, and about none of the blocks it already has an answer for.
    ///
    /// A block is named by its own content hash, which is what makes two
    /// messages quoting the same snippet one question, and a block that scrolls
    /// away and back no question at all. The hash covers the language as well as
    /// the text, because a language is what colours it.
    fn plugins_colour_code_visible(&mut self, room: &str, items: &[String]);
    /// Asks the plugins that badge people in the member list about the rows on
    /// screen, and no others: a large server costs what its list shows.
    ///
    /// A person every decorating plugin has answered about isn't asked again,
    /// so scrolling back up costs nothing after the first pass. The cache goes
    /// when the member list's snapshot changes.
    fn plugins_decorate_members(&mut self, room: &str, ids: &[String]);
}
impl PluginsEventsPeople for Application {
    fn plugins_roster(
        &mut self,
        room: Option<String>,
        members: Option<Arc<Vec<icebreak_model::chat::ChatMember>>>,
        account: Option<String>,
    ) {
        let (Some(room), Some(members)) = (room, members) else {
            return;
        };
        let Some(plugins) = self.state.plugins.as_mut() else {
            return;
        };
        let (joined, left) = plugins.roster_changes(&room, &members);
        if joined.is_empty() && left.is_empty() {
            return;
        }
        let network = plugin_network(Network::of(&room));
        let own = |person: &str| account.as_deref() == Some(person);
        let mut envelopes: Vec<EventEnvelope> = Vec::with_capacity(joined.len() + left.len());
        for (person, name) in joined {
            envelopes.push(envelope(
                EventKind::MemberJoin,
                network.clone(),
                Some(room.clone()),
                Some(person.clone()),
                own(&person),
                serde_json::json!({ "person": person, "name": name }),
            ));
        }
        for person in left {
            envelopes.push(envelope(
                EventKind::MemberLeave,
                network.clone(),
                Some(room.clone()),
                Some(person.clone()),
                own(&person),
                serde_json::json!({ "person": person }),
            ));
        }
        for event in envelopes {
            self.plugins_observe(event);
        }
    }

    fn plugins_presence(
        &mut self,
        room: Option<String>,
        members: Option<Arc<Vec<icebreak_model::chat::ChatMember>>>,
        account: Option<String>,
    ) {
        let (Some(room), Some(members)) = (room, members) else {
            return;
        };
        let Some(plugins) = self.state.plugins.as_mut() else {
            return;
        };
        // Asked before anything is compared: the member list is a `BTreeMap` of
        // every person in the server, and nobody paying for it is nobody to
        // tell.
        if !plugins.subscribes(EventKind::Presence) {
            return;
        }
        let changes = plugins.presence_changes(&members);
        if changes.is_empty() {
            return;
        }
        let names: std::collections::HashMap<&str, &str> = {
            let mut map = std::collections::HashMap::with_capacity(members.len());
            for member in members.iter() {
                map.entry(member.id.as_str())
                    .or_insert(member.name.as_str());
            }
            map
        };
        let network = plugin_network(Network::of(&room));
        let envelopes: Vec<EventEnvelope> = changes
            .into_iter()
            .map(|(person, presence)| {
                let own = account.as_deref() == Some(person.as_str());
                let name = names.get(person.as_str()).copied();
                envelope(
                    EventKind::Presence,
                    network.clone(),
                    Some(room.clone()),
                    Some(person.clone()),
                    own,
                    serde_json::json!({ "person": person, "presence": presence, "name": name }),
                )
            })
            .collect();
        for event in envelopes {
            self.plugins_observe(event);
        }
    }

    fn plugins_decorate_visible(&mut self, room: &str, items: &[String]) {
        if !self.plugins_on() {
            return;
        }
        let Some(plugins) = self.state.plugins.as_ref() else {
            return;
        };
        if !plugins.decorates() {
            return;
        }
        // An answer lands in the slots, and with none there is nowhere to
        // draw it: the interface makes them once it has built the enabled
        // plugins, and until then asking would cost a helper round trip per
        // row on screen for an answer that is dropped.
        if items.is_empty() || self.state.plugin_slots.is_none() {
            return;
        }
        // The timeline is the open room's, which is the room these rows are in:
        // `OverlayAction::VisibleMessages` only reports the selected conversation.
        // As Icebreak made it, not as a plugin's identity dressed it.
        let timeline = self
            .plugin_dress
            .as_ref()
            .filter(|kept| Arc::ptr_eq(&kept.messages_shown, &self.state.messages))
            .map_or(&self.state.messages, |kept| &kept.messages_made);
        let positions: std::collections::HashMap<&str, usize> = {
            let mut map = std::collections::HashMap::with_capacity(timeline.len());
            for (at, message) in timeline.iter().enumerate() {
                map.entry(message.item.as_str()).or_insert(at);
            }
            map
        };
        let rows: Vec<icebreak_plugin_api::message::DecorateRequest> = items
            .iter()
            .filter_map(|item| {
                let &at = positions.get(item.as_str())?;
                let before = at.checked_sub(1).and_then(|before| timeline.get(before));
                Some(decorate_request(
                    room,
                    &timeline[at],
                    before.map(std::sync::Arc::as_ref),
                ))
            })
            .collect();
        if rows.is_empty() {
            return;
        }
        if let Some(plugins) = self.state.plugins.as_mut() {
            plugins.decorate(&rows);
        }
    }

    fn plugins_identify(&mut self, room: &str, profile: &mut icebreak_model::chat::Profile) {
        let Some(plugins) = self.state.plugins.as_mut() else {
            return;
        };
        if !plugins.identifies() {
            return;
        }
        let server = plugin_server(room);
        let person = profile.id.clone();
        let own = plugin_account(&self.state).as_deref() == Some(profile.id.as_str());
        let Some(plugins) = self.state.plugins.as_mut() else {
            return;
        };
        // Asked about as Icebreak made them, before an answer dresses them.
        let request = icebreak_plugin_api::identity::IdentityRequest {
            person,
            server,
            name: profile.name.clone(),
            username: Some(profile.handle.clone()).filter(|handle| !handle.is_empty()),
            own,
        };
        // What is kept is drawn, even a stale answer, and the person is asked
        // again when it is due: asking costs nothing while it is fresh.
        if let Some(identity) = plugins.identity(&request.person, request.server.as_deref()) {
            decorate_profile(profile, &identity);
        }
        plugins.ask_identity(request);
    }

    fn plugins_identity_arrived(&mut self, person: &str, server: Option<&str>) -> Vec<AppEffect> {
        let Some(plugins) = self.state.plugins.as_mut() else {
            return Vec::new();
        };
        let shown = self
            .state
            .profile
            .as_ref()
            .is_some_and(|view| view.profile.id == person)
            || self
                .state
                .panel_profile
                .as_ref()
                .is_some_and(|view| view.profile.id == person);
        if !shown {
            // Nothing on screen shows them, so the answer is kept for the next
            // card that does and no frame is spent on it.
            return Vec::new();
        }
        let known = plugins.identity(person, server);
        if let Some(identity) = known {
            if let Some(view) = self
                .state
                .profile
                .as_mut()
                .map(Arc::make_mut)
                .filter(|view| view.profile.id == person)
            {
                decorate_profile(&mut view.profile, &identity);
            }
            if let Some(view) = self
                .state
                .panel_profile
                .as_mut()
                .map(Arc::make_mut)
                .filter(|view| view.profile.id == person)
            {
                decorate_profile(&mut view.profile, &identity);
            }
        }
        redraw_identity()
    }

    fn plugins_colour_code_visible(&mut self, room: &str, items: &[String]) {
        if items.is_empty() {
            return;
        }
        let Some(plugins) = self.state.plugins.as_ref() else {
            return;
        };
        if !plugins.colours_code() {
            return;
        }
        let messages_by_item: std::collections::HashMap<&str, &icebreak_model::chat::ChatMessage> = {
            let mut map = std::collections::HashMap::with_capacity(self.state.messages.len());
            for message in self.state.messages.iter() {
                map.entry(message.item.as_str()).or_insert(message.as_ref());
            }
            map
        };
        let mut asked: Vec<icebreak_plugin_api::code::CodeBlockRequest> = Vec::new();
        for item in items {
            let Some(message) = messages_by_item.get(item.as_str()) else {
                continue;
            };
            for (language, text) in icebreak_plugins_store::code_block::fences(&message.body) {
                let block = icebreak_plugins_store::code_block::hash(language.as_deref(), &text);
                if plugins.knows_code_block(&block) {
                    continue;
                }
                asked.push(icebreak_plugin_api::code::CodeBlockRequest {
                    block,
                    language,
                    text,
                });
            }
        }
        if asked.is_empty() {
            return;
        }
        if let Some(plugins) = self.state.plugins.as_mut() {
            plugins.ask_code_blocks(&asked, room);
        }
    }

    fn plugins_decorate_members(&mut self, room: &str, ids: &[String]) {
        // What the list draws follows the list whether or not a plugin runs to
        // answer: another room's list is another set of people, and what a
        // plugin said about the last one's is dropped here rather than asked
        // about again; the same room's new snapshot keeps every badge drawn
        // until its plugin answers again, so no frame shows the rows bare.
        if let Some(slots) = self.state.plugin_slots.as_deref_mut() {
            if self.badges_rooms.as_deref() != Some(room) {
                slots.members_changed();
                self.badges_rooms = Some(room.to_owned());
                self.badges_again = false;
            } else if std::mem::take(&mut self.badges_again) {
                slots.members_refreshed();
            }
        }
        if !self.plugins_on() || ids.is_empty() {
            return;
        }
        let decorators = match self.state.plugins.as_ref() {
            Some(plugins) if plugins.decorates_members() => {
                let count = plugins.member_decorator_count();
                if count == 0 {
                    return;
                }
                count
            }
            _ => return,
        };
        let pending_ids: Vec<&str> = {
            let Some(slots) = self.state.plugin_slots.as_deref() else {
                return;
            };
            ids.iter()
                .map(String::as_str)
                .filter(|id| slots.members_asked(id) < decorators)
                .collect()
        };
        if pending_ids.is_empty() {
            return;
        }
        // The server's owner, role names and role permissions, which a badge
        // that marks owners, admins or a role reads.
        let guild = self.state.directory_of(room).role_table(room);
        // The people as Icebreak made them, not as a plugin's identity dressed
        // them.
        let Some(members) = self.members_made() else {
            return;
        };
        let me = self.state.discord().user.as_deref();
        let members_by_id: std::collections::HashMap<&str, &icebreak_model::chat::ChatMember> = {
            let mut map = std::collections::HashMap::with_capacity(members.len());
            for member in members.iter() {
                map.entry(member.id.as_str()).or_insert(member);
            }
            map
        };
        let server = ids::split_room(room)
            .map(|(guild, _)| guild.to_owned())
            .filter(|guild| guild != ids::DM)
            .unwrap_or_default();
        let asked: Vec<icebreak_plugin_api::message::DecorateMemberRequest> = pending_ids
            .into_iter()
            .filter_map(|id| {
                members_by_id.get(id).copied().map(|member| {
                    icebreak_plugin_api::message::DecorateMemberRequest {
                        server: server.clone(),
                        room: room.to_owned(),
                        member: member.id.clone(),
                        name: member.name.clone(),
                        own: me == Some(member.id.as_str()),
                        bot: member.bot,
                        roles: member.roles.to_vec(),
                        role_names: guild
                            .as_ref()
                            .map(|RoleTable { names, .. }| {
                                member
                                    .roles
                                    .iter()
                                    .map(|role| names.get(role).cloned().unwrap_or_default())
                                    .collect()
                            })
                            .unwrap_or_default(),
                        owner: guild.as_ref().is_some_and(|table| {
                            table.owner.as_deref() == Some(member.id.as_str())
                        }),
                        permissions: guild
                            .as_ref()
                            .map(|RoleTable { bits, everyone, .. }| {
                                let everyone = bits.get(everyone).copied().unwrap_or(0);
                                member
                                    .roles
                                    .iter()
                                    .filter_map(|role| bits.get(role))
                                    .fold(everyone, |all, bits| all | bits)
                                    .to_string()
                            })
                            .unwrap_or_default(),
                    }
                })
            })
            .collect();
        if asked.is_empty() {
            return;
        }
        if let Some(plugins) = self.state.plugins.as_mut() {
            plugins.decorate_members(&asked);
        }
    }
}
