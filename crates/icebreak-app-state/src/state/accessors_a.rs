//! Reading `AppState`: what the window and the areas ask of it.

use super::*;
use icebreak_model::chat::{Delivery, Staged};

impl AppState {
    /// The profile editor, to change: counted in
    /// [`Self::profile_editor_changes`].
    pub fn edited_profile(&mut self) -> Option<&mut ProfileEditor> {
        let editor = self.profile_editor.as_mut()?;
        self.profile_editor_changes = self.profile_editor_changes.wrapping_add(1);
        Some(editor)
    }

    pub fn profile_editor_changed(&mut self) {
        self.profile_editor_changes = self.profile_editor_changes.wrapping_add(1);
    }

    /// One of the people lists changed (see [`Self::people_changes`]).
    pub fn people_changed(&mut self) {
        self.people_changes = self.people_changes.wrapping_add(1);
    }

    /// The Discord account's status is Do Not Disturb, `dnd`, which silences
    /// its notifications and ringing.
    pub fn do_not_disturb(&self) -> bool {
        self.discord().presence == Some(AccountPresence::DoNotDisturb)
    }

    pub fn selected_room(&self) -> Option<&ChatRoom> {
        self.rooms
            .iter()
            .map(Arc::as_ref)
            .find(|room| Some(&room.id) == self.selected.as_ref())
    }

    /// Whether Icebreak can show the place one of Discord's links names, as
    /// the action it maps to would; the browser opens the rest, such as a
    /// server the account isn't in, or any link while Discord is offline.
    #[cfg(feature = "discord")]
    pub fn opens_discord_route(&self, route: &discord::DiscordRoute) -> bool {
        use discord::DiscordRoute;
        let server = |guild: &str| {
            let id = discord::server_id(guild);
            self.servers.iter().any(|server| server.id == id)
        };
        match route {
            DiscordRoute::Invite { .. } => self.discord().online || self.preview,
            DiscordRoute::Authorize { .. } => self.discord().online || self.preview,
            // The event is looked up before it shows.
            DiscordRoute::Event { guild, .. } => {
                (self.discord().online || self.preview) && server(guild)
            }
            DiscordRoute::Gift { .. } => self.discord().online || self.preview,
            // A plugin's sign-in coming back, whatever is open.
            #[cfg(feature = "plugins")]
            DiscordRoute::PluginSignIn { .. } => self.plugins.is_some(),
            #[cfg(not(feature = "plugins"))]
            DiscordRoute::PluginSignIn { .. } => false,
            DiscordRoute::DirectMessages => self.discord().linked,
            DiscordRoute::Server { guild } => server(guild),
            DiscordRoute::Channel { guild, channel }
            | DiscordRoute::Message { guild, channel, .. } => {
                let room = discord::room_id(guild, channel);
                self.rooms.iter().any(|known| known.id == room)
                    // One not listed may be a thread, which opening asks for.
                    || (self.discord().online
                        && !self.preview
                        && guild != ids::DM
                        && server(guild))
            }
            DiscordRoute::User { user } => {
                self.discord().online
                    || self
                        .discord()
                        .friends
                        .iter()
                        .any(|friend| &friend.id == user)
                    || (self.selected_room().is_some() && self.person(user).is_some())
            }
        }
    }

    pub fn draft(&self) -> &str {
        self.selected
            .as_ref()
            .and_then(|id| self.drafts.get(id))
            .map_or("", String::as_str)
    }

    /// The draft of the room with this id, such as the thread beside's.
    pub fn draft_in(&self, room: &str) -> &str {
        self.drafts.get(room).map_or("", String::as_str)
    }

    /// The files waiting in the selected room's composer.
    pub fn staged(&self) -> &[Staged] {
        self.selected
            .as_ref()
            .and_then(|id| self.staged.get(id))
            .map_or(&[], Vec::as_slice)
    }

    /// The message being edited, in the selected room or the thread beside.
    pub fn edit(&self) -> Option<&Editing> {
        self.edit.as_ref()
    }

    pub fn compose(&self) -> Option<&Compose> {
        self.selected.as_ref().and_then(|id| self.compose.get(id))
    }

    /// A message the selected room or the thread beside it shows.
    pub fn message(&self, item: &str) -> Option<&ChatMessage> {
        self.messages
            .iter()
            .chain(self.aside.iter().flat_map(|aside| aside.messages.iter()))
            .find(|message| message.item == item)
            .map(Arc::as_ref)
    }

    /// A sent Discord message's link, as Copy Message Link copies it, and
    /// its id, as Copy Message ID does; none for any other message.
    pub fn message_link(&self, item: &str) -> Option<(String, String)> {
        let room = self.room_of(item)?;
        let id = ids::item_order(item)?;
        if Network::of(room) != Network::Discord || self.message(item)?.delivery != Delivery::Sent {
            return None;
        }
        Some((format!("{}/{id}", network_link(room)), id.to_string()))
    }

    /// A Discord message's link and id, as [`Self::message_link`] gives
    /// them, from its room and item: for one found by a search, which
    /// needn't be in the timeline. None for any other network's.
    pub fn found_link(room: &str, item: &str) -> Option<(String, String)> {
        let id = ids::item_order(item)?;
        (Network::of(room) == Network::Discord)
            .then(|| (format!("{}/{id}", network_link(room)), id.to_string()))
    }

    /// Whether this account's devices can write to the selected room.
    pub fn can_write(&self) -> bool {
        !self.busy
            && self.room_ready
            && self.shows_text()
            && self.selected_room().is_some_and(|room| self.writable(room))
    }

    /// Whether this device can write to a conversation: an encrypted Matrix
    /// room from a verified device, or a Discord channel that allows it while
    /// Discord is connected.
    pub fn writable(&self, room: &ChatRoom) -> bool {
        if !room.has_text() {
            false
        } else if room.network == Network::Discord {
            self.discord().online && !room.locked && !room.read_only
        } else {
            self.preview || (self.primary().trusted && room.encrypted)
        }
    }

    /// What reacting this device may do in a conversation: what a Discord
    /// channel allows while Discord is connected, which a read-only channel
    /// may; and in a Matrix room, all of it where it may write.
    pub fn reactable(&self, room: &ChatRoom) -> Reacts {
        if !room.has_text() {
            Reacts::None
        } else if room.network == Network::Discord {
            if self.discord().online && !room.locked {
                room.reacts
            } else {
                Reacts::None
            }
        } else if self.writable(room) {
            Reacts::Any
        } else {
            Reacts::None
        }
    }

    /// Text channels and group DMs list their members; voice channels and
    /// one-to-one DMs don't.
    pub fn lists_members(&self) -> bool {
        self.selected_room()
            .is_some_and(|room| !room.voice && !room.forum && !(room.direct && room.members <= 2))
    }

    /// The open one-to-one DM, whose other person has a profile.
    pub fn one_to_one(&self) -> Option<&ChatRoom> {
        self.selected_room()
            .filter(|room| room.direct && room.members <= 2 && room.person.is_some())
    }

    /// A dialog that takes the keyboard is open, over which the quick
    /// switcher doesn't open and a link handed from outside waits.
    pub fn dialog_open(&self) -> bool {
        self.interaction_modal.is_some()
            || self.select_menu.is_some()
            || !self.mfa.is_empty()
            || self.forwarding.is_some()
            || self.new_dm.is_some()
            || self.add_friend.is_some()
            || self.manage_accounts.is_some()
            || self.status_editor.is_some()
            || self.person_dialog.is_some()
            || self.invite.is_some()
            || self.join.is_some()
            || self.create_server.is_some()
            || self.oauth.is_some()
            || self.scheduled_event.is_some()
            || self.gift.is_some()
            || self.channel_dialog.is_some()
            || self.leave.is_some()
            || self.move_sync.is_some()
            || self.profile_editor.is_some()
            || self.server_settings.is_some()
            || self.channel_settings.is_some()
            || self.poll_draft.is_some()
            || self.confirm_delete.is_some()
            || self.confirm_end_poll.is_some()
            || self.reactions.is_some()
            || self.add_people.is_some()
            || self.group_edit.is_some()
            || self.switch_voice.is_some()
            || self.viewer.is_some()
    }
}
