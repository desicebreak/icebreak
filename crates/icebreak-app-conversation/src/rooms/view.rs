//! What is on screen of a conversation: its pictures, history, selection and lists.

use super::*;
use icebreak_model::chat::sync_list;

#[doc(hidden)]
pub trait RoomsViewActions {
    fn load_pictures(&mut self, urls: Vec<String>) -> Vec<Effect>;
    /// Asks for `urls` that aren't in memory, those already asked for too, so
    /// the download of each moves ahead of what was asked for since.
    fn load_pictures_first(&mut self, urls: Vec<String>) -> Vec<Effect>;
    /// Steps back or forward through the places visited, to the next one
    /// still there.
    fn walk_history(&mut self, back: bool) -> Vec<Effect>;
    fn select(&mut self, id: String) -> Vec<Effect>;
    fn restore_selection(&mut self) -> Vec<Effect>;
    /// The conversation `navigation` opens on: the one last open there, or
    /// its first.
    fn opens_on(&self, navigation: &Navigation) -> Option<&str>;
    /// Closes the conversation on screen, leaving none selected.
    fn deselect(&mut self) -> Vec<Effect>;
    /// Leaving a channel or thread marked unread lets it be read again.
    fn let_go_unread(&mut self);
    /// Shows the Matrix and Discord lists together, leaving a server or
    /// conversation that disappeared.
    fn show_lists(&mut self) -> Vec<Effect>;
    fn open_dm_screen(&mut self, screen: DmScreen) -> Vec<Effect>;
    /// Reading the newest messages of an unread Discord channel reads it,
    /// as Discord's client does: once they're in view with the window in
    /// front, and the "New" divider is placed, so the view isn't about to
    /// jump to it, and Mark Unread didn't mark it unread since it opened. A
    /// forum reads on showing it. Matrix rooms are read in the backend.
    fn mark_discord_read(&self) -> Vec<Effect>;
}
impl RoomsViewActions for Application {
    fn load_pictures(&mut self, urls: Vec<String>) -> Vec<Effect> {
        // A marketplace row's icon is in the catalog's own bytes, not on a
        // server: it is decoded here, and only the rows on screen ask for it.
        #[cfg(feature = "plugins")]
        let urls = self.tap_plugin_icons(urls);
        let wanted: Vec<String> = urls
            .into_iter()
            .filter(|url| self.requested_pictures.insert(url.clone()))
            .collect();
        if wanted.is_empty() || self.state.preview {
            vec![]
        } else {
            vec![Effect::Backend(Command::Media(MediaCommand::Pictures(
                wanted,
            )))]
        }
    }

    fn load_pictures_first(&mut self, urls: Vec<String>) -> Vec<Effect> {
        let wanted: Vec<String> = urls
            .into_iter()
            .filter(|url| !url.is_empty() && !self.state.pictures.contains_key(url))
            .collect();
        if wanted.is_empty() || self.state.preview {
            return vec![];
        }
        self.requested_pictures.extend(wanted.iter().cloned());
        vec![Effect::Backend(Command::Media(MediaCommand::Pictures(
            wanted,
        )))]
    }

    fn walk_history(&mut self, back: bool) -> Vec<Effect> {
        let state = &mut self.state;
        let current = state.place();
        let target = loop {
            let stack = if back {
                &mut state.nav_back
            } else {
                &mut state.nav_forward
            };
            let Some(place) = stack.pop() else {
                return vec![];
            };
            if Some(&place) != current.as_ref() && state.place_exists(&place) {
                break place;
            }
        };
        if let Some(current) = current {
            let other = if back {
                &mut state.nav_forward
            } else {
                &mut state.nav_back
            };
            other.push(current);
        }
        state.nav_walking = true;
        let effects = self.show_place(target);
        self.state.nav_walking = false;
        effects
    }

    fn select(&mut self, id: String) -> Vec<Effect> {
        self.select_showing(id, false)
    }

    fn restore_selection(&mut self) -> Vec<Effect> {
        let next = self.opens_on(&self.state.navigation).map(str::to_owned);
        if let Some(id) = next {
            self.select(id)
        } else {
            self.deselect()
        }
    }

    fn opens_on(&self, navigation: &Navigation) -> Option<&str> {
        let remembered = self.last_selected.get(navigation);
        self.state
            .rooms_in(navigation)
            .find(|room| Some(&room.id) == remembered)
            // A message request opens only when chosen.
            .or_else(|| self.state.rooms_in(navigation).find(|room| !room.request))
            .map(|room| room.id.as_str())
    }

    fn deselect(&mut self) -> Vec<Effect> {
        // A room a plugin shows beside stays, as on the friends list.
        let mut effects = if self.state.aside.as_ref().is_some_and(|aside| aside.split) {
            vec![]
        } else {
            self.close_aside()
        };
        effects.extend(self.close_room());
        effects
    }

    fn let_go_unread(&mut self) {
        let aside = self.state.aside.as_ref().map(|aside| &aside.room);
        let selected = self.state.selected.as_ref();
        self.held_unread
            .take_if(|held| Some(&*held) != selected && Some(&*held) != aside);
    }

    fn show_lists(&mut self) -> Vec<Effect> {
        // Every account's lists, as their views share them.
        let state = &mut self.state;
        let same_rooms = same_slices(
            &self.shown_rooms_ptrs,
            state
                .accounts
                .iter()
                .filter_map(|account| account.view.as_ref())
                .map(|view| &view.rooms),
        ) && (!self.shown_rooms_ptrs.is_empty() || state.rooms.is_empty());
        let rooms = if same_rooms {
            false
        } else {
            self.shown_rooms_ptrs.clear();
            self.shown_rooms_ptrs.extend(
                state
                    .accounts
                    .iter()
                    .filter_map(|account| account.view.as_ref())
                    .map(|view| Arc::downgrade(&view.rooms)),
            );
            sync_list(
                &mut state.rooms,
                state
                    .accounts
                    .iter()
                    .filter_map(|account| account.view.as_ref())
                    .flat_map(|view| view.rooms.iter()),
            )
        };
        let same_servers = same_slices(
            &self.shown_servers_ptrs,
            state
                .accounts
                .iter()
                .filter_map(|account| account.view.as_ref())
                .map(|view| &view.servers),
        ) && (!self.shown_servers_ptrs.is_empty() || state.servers.is_empty());
        let servers = if same_servers {
            false
        } else {
            self.shown_servers_ptrs.clear();
            self.shown_servers_ptrs.extend(
                state
                    .accounts
                    .iter()
                    .filter_map(|account| account.view.as_ref())
                    .map(|view| Arc::downgrade(&view.servers)),
            );
            sync_list(
                &mut state.servers,
                state
                    .accounts
                    .iter()
                    .filter_map(|account| account.view.as_ref())
                    .flat_map(|view| view.servers.iter()),
            )
        };
        if rooms || servers {
            self.state.list_changes = self.state.list_changes.wrapping_add(1);
        }
        if let Navigation::Server(id) = &self.state.navigation
            && !self.state.servers.iter().any(|server| &server.id == id)
        {
            self.state.navigation = Navigation::DirectMessages;
        }
        // The conversation on its way takes over from what shows.
        if self.state.opening.is_some() {
            return vec![];
        }
        // A screen of the DM list stands in for a conversation, as Browse
        // Channels does for a server's.
        if self.state.dm_screen.is_some() && self.state.navigation == Navigation::DirectMessages {
            return vec![];
        }
        match &self.state.browse {
            Some(browse) if Navigation::Server(browse.server.clone()) == self.state.navigation => {
                return vec![];
            }
            Some(_) => self.state.browse = None,
            None => {}
        }
        if !self
            .state
            .rooms
            .iter()
            .any(|room| Some(&room.id) == self.state.selected.as_ref() && self.state.in_scope(room))
        {
            return self.restore_selection();
        }
        vec![]
    }

    fn open_dm_screen(&mut self, screen: DmScreen) -> Vec<Effect> {
        if self.state.navigation != Navigation::DirectMessages {
            return vec![];
        }
        if self.state.dm_screen == Some(screen) {
            // A conversation was on its way in its place.
            return match self.state.opening {
                Some(_) => self.leave_opening(HistoryPlace::Dm(screen)),
                None => vec![],
            };
        }
        let open = self.state.dm_screen.is_some();
        // The add-friend page is part of the friends screen.
        self.state.add_friend = None;
        if !self.state.nav_walking {
            let previous = self.state.place();
            self.state.record_visit(previous, &HistoryPlace::Dm(screen));
        }
        self.state.dm_screen = Some(screen);
        // The DM home was left on a screen, not the conversation before it.
        self.last_selected.remove(&Navigation::DirectMessages);
        if open { vec![] } else { self.deselect() }
    }

    fn mark_discord_read(&self) -> Vec<Effect> {
        match self.state.selected_room() {
            Some(room)
                // A window of older messages doesn't read the newest.
                if self.state.room_ready
                    && !self.state.detached
                    && (room.forum || self.state.reading && self.read_marker.is_none())
                    && room.network == Network::Discord
                    && (room.unread > 0 || room.mentions > 0)
                    && self.held_unread.as_ref() != Some(&room.id) =>
            {
                vec![Effect::Backend(Command::Room(RoomCommand::MarkRead {
                    room: room.id.clone(),
                    sync: self.state.sync_discord_reads,
                }))]
            }
            _ => vec![],
        }
    }
}

fn same_slices<'a, T: 'a>(
    cached: &[std::sync::Weak<[Arc<T>]>],
    current: impl Iterator<Item = &'a Arc<[Arc<T>]>>,
) -> bool {
    let mut cached = cached.iter();
    let mut current = current;
    loop {
        match (cached.next(), current.next()) {
            (Some(was), Some(now)) if std::ptr::eq(was.as_ptr(), Arc::as_ptr(now)) => {}
            (None, None) => return true,
            _ => return false,
        }
    }
}
