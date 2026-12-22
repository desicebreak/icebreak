//! Direct messages: starting, pinning, muting and closing them.

use super::*;

#[doc(hidden)]
pub trait RoomsPeopleActions {
    fn message_person(&mut self, user: String) -> Vec<Effect>;
    fn message_from_profile(&mut self, user: String, text: String) -> Vec<Effect>;
    /// Sends what [`Action::MessageFromProfile`] holds once its DM is open
    /// and ready to send, or drops it once something else shows after it.
    fn send_pending_message(&mut self) -> Vec<Effect>;
    /// Marks a conversation read, or every conversation of a server, a
    /// folder of servers or a Discord category. The open conversation's
    /// unread banner goes with it, as Discord's does.
    fn mark_read(&mut self, id: String) -> Vec<Effect>;
    /// Adds or removes one Discord reference in the account's Favorites.
    fn favorite_channel(&self, room: String, favorite: bool) -> Vec<Effect>;
    /// Pins a listed DM to the top of the DM list, or unpins it.
    fn pin(&mut self, room: String, pinned: bool) -> Vec<Effect>;
    fn close_dm(&mut self, room: String) -> Vec<Effect>;
    /// Asks before leaving a Discord group DM, from its menu, as Discord's
    /// client does.
    fn ask_leave_group(&mut self, room: String) -> Vec<Effect>;
    fn mute_dm(&self, room: String, muting: Muting) -> Vec<Effect>;
    fn open_new_dm(&mut self) -> Vec<Effect>;
    fn start_dm(&mut self, contact: Contact) -> Vec<Effect>;
}
impl RoomsPeopleActions for Application {
    fn message_person(&mut self, user: String) -> Vec<Effect> {
        if let Some(room) = self.state.dm_with(&user) {
            let room = room.id.clone();
            return self.dispatch(Action::Open(room));
        }
        if !self.state.can_message(&user) {
            return vec![];
        }
        self.starting_dm = true;
        let discord = !user.starts_with('@');
        vec![Effect::Backend(Command::People(PeopleCommand::StartDm {
            id: user,
            discord,
        }))]
    }

    fn message_from_profile(&mut self, user: String, text: String) -> Vec<Effect> {
        let me = self.state.discord().user.as_deref() == Some(user.as_str())
            || self.state.primary().signed_in.as_deref() == Some(user.as_str());
        if text.trim().is_empty() || me || !self.state.can_message(&user) {
            return vec![];
        }
        self.state.profile = None;
        self.pending_message = Some(PendingMessage {
            user: user.clone(),
            text,
            shown: false,
        });
        if self
            .state
            .dm_with(&user)
            .is_some_and(|dm| self.state.selected.as_ref() == Some(&dm.id))
        {
            return self.send_pending_message();
        }
        self.message_person(user)
    }

    fn send_pending_message(&mut self) -> Vec<Effect> {
        let Some(pending) = &mut self.pending_message else {
            return vec![];
        };
        let dm = self
            .state
            .dm_with(&pending.user)
            .map(|room| room.id.clone());
        let Some(room) = dm.filter(|dm| self.state.selected.as_ref() == Some(dm)) else {
            if pending.shown {
                self.pending_message = None;
            }
            return vec![];
        };
        pending.shown = true;
        if !self.state.room_ready || self.state.sending.is_some() {
            return vec![];
        }
        let text = self
            .pending_message
            .take()
            .map(|pending| pending.text)
            .unwrap_or_default();
        self.send_text_in(room, text)
    }

    fn mark_read(&mut self, id: String) -> Vec<Effect> {
        if self.state.selected.as_deref() == Some(id.as_str()) {
            self.state.caught_up = true;
        }
        if !self.tap_menu_choices(&id).contains(&MenuChoice::MarkRead) {
            return vec![];
        }
        let sync = self.state.sync_discord_reads;
        let rooms: Vec<String> = if self.state.servers.iter().any(|server| server.id == id) {
            self.state
                .unread_channels(&id)
                .map(|room| room.id.clone())
                .collect()
        } else if self.state.is_folder(&id) {
            self.state
                .unread_in_folder(&id)
                .map(|room| room.id.clone())
                .collect()
        } else if self.state.is_category(&id) {
            self.unread_in_category(&id)
        } else {
            vec![id]
        };
        if rooms
            .iter()
            .any(|room| self.state.selected.as_deref() == Some(room.as_str()))
        {
            self.state.caught_up = true;
        }
        // The inbox's messages of a room read go: those it has next time
        // are new.
        for room in &rooms {
            self.state.unreads.remove(room);
        }
        rooms
            .into_iter()
            .map(|room| Effect::Backend(Command::Room(RoomCommand::MarkRead { room, sync })))
            .collect()
    }

    fn favorite_channel(&self, room: String, favorite: bool) -> Vec<Effect> {
        let choice = if favorite {
            MenuChoice::AddFavorite
        } else {
            MenuChoice::RemoveFavorite
        };
        if !self.state.menu_choices(&room).contains(&choice) {
            return vec![];
        }
        vec![Effect::Backend(Command::Room(
            RoomCommand::FavoriteChannel { room, favorite },
        ))]
    }

    fn pin(&mut self, room: String, pinned: bool) -> Vec<Effect> {
        let choice = if pinned {
            MenuChoice::Pin
        } else {
            MenuChoice::Unpin
        };
        if self.state.menu_choices(&room).contains(&choice) {
            self.state.pinned.retain(|id| *id != room);
            if pinned {
                self.state.pinned.push(room);
            }
            self.state.people_changed();
        }
        vec![]
    }

    fn close_dm(&mut self, room: String) -> Vec<Effect> {
        if !self
            .state
            .menu_choices(&room)
            .contains(&MenuChoice::CloseDm)
        {
            return vec![];
        }
        // Closed, it isn't pinned either.
        self.state.pinned.retain(|id| *id != room);
        self.state.people_changed();
        vec![Effect::Backend(Command::People(PeopleCommand::CloseDm {
            room,
        }))]
    }

    fn ask_leave_group(&mut self, room: String) -> Vec<Effect> {
        if !self
            .state
            .menu_choices(&room)
            .contains(&MenuChoice::LeaveGroup)
        {
            return vec![];
        }
        let name = self
            .state
            .rooms
            .iter()
            .find(|known| known.id == room)
            .map(|known| known.name.clone())
            .unwrap_or_default();
        self.state.leave = Some(LeaveDialog {
            place: room,
            name,
            group: true,
            silent: false,
            leaving: false,
            error: None,
        });
        vec![]
    }

    fn mute_dm(&self, room: String, muting: Muting) -> Vec<Effect> {
        let choice = if muting == Muting::Off {
            MenuChoice::Unmute
        } else {
            MenuChoice::Mute
        };
        if !self.state.menu_choices(&room).contains(&choice) {
            return vec![];
        }
        vec![Effect::Backend(Command::Room(RoomCommand::Mute {
            room,
            muting,
        }))]
    }

    fn open_new_dm(&mut self) -> Vec<Effect> {
        if self.state.preview {
            return vec![];
        }
        self.state.new_dm = Some(NewDm::default());
        vec![Effect::Backend(Command::People(
            PeopleCommand::FindPeople {
                query: String::new(),
            },
        ))]
    }

    fn start_dm(&mut self, contact: Contact) -> Vec<Effect> {
        let Some(new_dm) = self.state.new_dm.as_mut().filter(|new_dm| !new_dm.starting) else {
            return vec![];
        };
        new_dm.starting = true;
        new_dm.error = None;
        vec![Effect::Backend(Command::People(PeopleCommand::StartDm {
            id: contact.id,
            discord: contact.discord,
        }))]
    }
}
