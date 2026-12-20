//! What a conversation's header opens: its pinned messages, a search of a
//! DM's messages or a whole server's, and the picker that adds friends to a
//! DM.
use icebreak_model::capability::Capability;

use crate::prelude::*;
use crate::*;
use icebreak_app_state::state::header::MAX_LENGTH;
#[cfg(feature = "discord")]
use icebreak_discord_proto::search::asks_anything;
use icebreak_model::chat::{SearchSort, Searched};
use icebreak_protocol::chat::PickedPicture;

#[doc(hidden)]
pub trait HeaderActions {
    fn show_pins(&mut self, shown: bool) -> Vec<Effect>;
    fn pins_came(&mut self, room: String, result: Result<Vec<ChatMessage>, String>);
    /// Searches for `query` from the box, the newest first, as each new
    /// search from Discord's box does; or with nothing typed, ends the
    /// search. Discord doesn't search a box holding only filters' keys, nor
    /// past its longest.
    fn search(&mut self, query: String) -> Vec<Effect>;
    /// Shows `page` of the results, unless a page is on its way, as the
    /// client's pages wait for the one asked for.
    fn search_page(&mut self, page: u32) -> Vec<Effect>;
    /// Searches again in `sort`'s order from the first page; not while a
    /// search is on its way, as the client's Sort menu waits.
    fn search_sort(&mut self, sort: SearchSort) -> Vec<Effect>;
    /// Takes a page of results for the search on screen, if it's the page
    /// it asked for, or Discord's word that it's still indexing.
    fn found(
        &mut self,
        place: String,
        query: String,
        sort: SearchSort,
        offset: u32,
        result: Result<Searched, String>,
    );
    fn open_add_people(&mut self) -> Vec<Effect>;
    fn choose_person(&mut self, user: String) -> Vec<Effect>;
    /// Adds those chosen to the group DM, or with a one-to-one DM, makes a
    /// group of them and its other person, as Discord's client does; the
    /// DM itself stays as it was.
    fn add_people(&mut self) -> Vec<Effect>;
    /// A group made opens once the DM list has it.
    fn group_changed(&mut self, result: Result<String, String>);
    /// Opens Discord's Edit Group for a group DM, from its header, its
    /// menu or a notice: the field holds the group's own name, empty with
    /// its members' names suggested for a group without one, as Discord's
    /// client has it.
    fn open_group_edit(&mut self, room: String) -> Vec<Effect>;
    fn group_edit_icon(&mut self, icon: Option<std::path::PathBuf>) -> Vec<Effect>;
    fn group_icon_read(&mut self, result: Result<PickedPicture, String>);
    fn save_group_edit(&mut self) -> Vec<Effect>;
    fn group_edited(&mut self, result: Result<(), String>);
}

#[cfg(not(feature = "discord"))]
fn asks_anything(_query: &str, _server: bool) -> bool {
    false
}
impl HeaderActions for Application {
    fn show_pins(&mut self, shown: bool) -> Vec<Effect> {
        self.state.pins = None;
        let Some(room) = self
            .state
            .conversation_that(|can| can.contains(Capability::Pins))
            // A forum's messages are its posts'.
            .filter(|room| shown && !room.forum)
            .map(|room| room.id.clone())
        else {
            return vec![];
        };
        self.state.add_people = None;
        self.state.group_edit = None;
        let mut effects = self.close_threads();
        self.state.pins = Some(Pins {
            room: room.clone(),
            messages: None,
        });
        effects.push(Effect::Backend(Command::Discord(DiscordCommand::Pins {
            room,
        })));
        effects
    }

    fn pins_came(&mut self, room: String, result: Result<Vec<ChatMessage>, String>) {
        if let Some(pins) = self.state.pins.as_mut().filter(|pins| pins.room == room) {
            pins.messages = Some(result);
        }
    }

    fn search(&mut self, query: String) -> Vec<Effect> {
        let query: String = query.trim().chars().take(MAX_LENGTH).collect();
        let (Some(place), false) = (self.state.search_place(), query.is_empty()) else {
            self.state.search = None;
            return vec![];
        };
        if !asks_anything(&query, discord::parse_server(&place).is_some()) {
            return vec![];
        }
        let sort = SearchSort::Newest;
        // The count shown stays while the same search runs again, as the
        // client keeps it for the same query and order.
        let total = self
            .state
            .search
            .as_ref()
            .filter(|known| known.place == place && known.query == query && known.sort == sort)
            .map_or(0, |known| known.total);
        let search = Search {
            place,
            query,
            sort,
            total,
            loading: true,
            ..Search::default()
        };
        let command = search_command(&search);
        self.state.search = Some(search);
        vec![command]
    }

    fn search_page(&mut self, page: u32) -> Vec<Effect> {
        let Some(search) = self
            .state
            .search
            .as_mut()
            .filter(|search| !search.loading && page < search.pages().max(1))
        else {
            return vec![];
        };
        search.page = page;
        search.loading = true;
        search.error = None;
        vec![search_command(search)]
    }

    fn search_sort(&mut self, sort: SearchSort) -> Vec<Effect> {
        let Some(search) = self
            .state
            .search
            .as_mut()
            .filter(|search| !search.loading && search.sort != sort)
        else {
            return vec![];
        };
        search.sort = sort;
        search.page = 0;
        search.loading = true;
        search.error = None;
        vec![search_command(search)]
    }

    fn found(
        &mut self,
        place: String,
        query: String,
        sort: SearchSort,
        offset: u32,
        result: Result<Searched, String>,
    ) {
        let Some(search) = self.state.search.as_mut().filter(|search| {
            search.loading
                && search.place == place
                && search.query == query
                && search.sort == sort
                && search.page * SEARCH_PAGE == offset
        }) else {
            return;
        };
        if let Ok(Searched::Indexing { again }) = result {
            search.indexing = true;
            search.loading = again;
            return;
        }
        search.loading = false;
        search.indexing = false;
        match result {
            Ok(Searched::Indexing { .. }) => {}
            Ok(Searched::Page {
                total,
                hits,
                words,
                indexing_older,
            }) => {
                search.indexing_older = indexing_older;
                search.total = total;
                search.words = words;
                search.results = hits;
            }
            Err(error) => search.error = Some(error),
        }
    }

    fn open_add_people(&mut self) -> Vec<Effect> {
        let room = self
            .state
            .dm_that(|can| can.contains(Capability::GroupDms))
            .filter(|_| self.state.discord_online)
            .map(|room| room.id.clone());
        if let Some(room) = room {
            self.state.pins = None;
            self.state.group_edit = None;
            self.state.add_people = Some(AddPeople {
                room,
                ..AddPeople::default()
            });
        }
        vec![]
    }

    fn choose_person(&mut self, user: String) -> Vec<Effect> {
        let room = self.state.group_room();
        let Some(picker) = self
            .state
            .add_people
            .as_mut()
            .filter(|picker| !picker.adding)
        else {
            return vec![];
        };
        if let Some(index) = picker.chosen.iter().position(|chosen| chosen == &user) {
            picker.chosen.remove(index);
        } else if picker.chosen.len() < room {
            picker.chosen.push(user);
        }
        picker.error = None;
        vec![]
    }

    fn add_people(&mut self) -> Vec<Effect> {
        let person = self.state.one_to_one().and_then(|room| room.person.clone());
        let Some(picker) = self
            .state
            .add_people
            .as_mut()
            .filter(|picker| !picker.adding && !picker.chosen.is_empty())
        else {
            return vec![];
        };
        picker.adding = true;
        picker.error = None;
        let command = match person {
            Some(person) => DiscordCommand::AddToGroup {
                room: None,
                users: std::iter::once(person)
                    .chain(picker.chosen.iter().cloned())
                    .collect(),
            },
            None => DiscordCommand::AddToGroup {
                room: Some(picker.room.clone()),
                users: picker.chosen.clone(),
            },
        };
        vec![Effect::Backend(Command::Discord(command))]
    }

    fn group_changed(&mut self, result: Result<String, String>) {
        match result {
            Ok(room) => {
                if self.state.add_people.take().is_some()
                    && self.state.selected.as_ref() != Some(&room)
                {
                    self.pending_open = Some(room);
                }
            }
            Err(error) => match &mut self.state.add_people {
                Some(picker) => {
                    picker.adding = false;
                    picker.error = Some(error);
                }
                None => self.state.notice = Some(error),
            },
        }
    }

    fn open_group_edit(&mut self, room: String) -> Vec<Effect> {
        if !self
            .state
            .menu_choices(&room)
            .contains(&MenuChoice::EditGroup)
        {
            return vec![];
        }
        let Some(group) = self.state.rooms.iter().find(|known| known.id == room) else {
            return vec![];
        };
        let name = if group.named {
            group.name.clone()
        } else {
            String::new()
        };
        let placeholder = if group.named {
            String::new()
        } else {
            group.name.clone()
        };
        let has_icon = group.avatar.is_some();
        self.state.pins = None;
        self.state.add_people = None;
        self.state.group_edit = Some(GroupEdit {
            room,
            initial_name: name.clone(),
            name,
            placeholder,
            has_icon,
            ..GroupEdit::default()
        });
        vec![]
    }

    fn group_edit_icon(&mut self, icon: Option<std::path::PathBuf>) -> Vec<Effect> {
        let Some(edit) = self.state.group_edit.as_mut().filter(|edit| !edit.saving) else {
            return vec![];
        };
        edit.error = None;
        match icon {
            None => {
                edit.icon = Some(None);
                edit.reading_icon = false;
                vec![]
            }
            Some(path) => {
                edit.reading_icon = true;
                vec![Effect::Backend(Command::Discord(
                    DiscordCommand::ReadGroupIcon(path),
                ))]
            }
        }
    }

    fn group_icon_read(&mut self, result: Result<PickedPicture, String>) {
        let Some(edit) = self.state.group_edit.as_mut() else {
            return;
        };
        edit.reading_icon = false;
        match result {
            Ok(picture) => {
                edit.icon = Some(Some(picture));
                edit.error = None;
            }
            Err(error) => {
                edit.error = Some(error);
            }
        }
    }

    fn save_group_edit(&mut self) -> Vec<Effect> {
        let Some(edit) = self
            .state
            .group_edit
            .as_mut()
            .filter(|edit| !edit.saving && !edit.reading_icon)
        else {
            return vec![];
        };
        let trimmed = edit.name.trim();
        let name = (trimmed != edit.initial_name.trim()).then(|| trimmed.to_owned());
        let icon = edit.icon.clone();
        if name.is_none() && icon.is_none() {
            self.state.group_edit = None;
            return vec![];
        }
        edit.saving = true;
        edit.error = None;
        let room = edit.room.clone();
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::EditGroupDm { room, name, icon },
        ))]
    }

    fn group_edited(&mut self, result: Result<(), String>) {
        match result {
            Ok(()) => {
                self.state.group_edit = None;
            }
            Err(error) => match &mut self.state.group_edit {
                Some(edit) => {
                    edit.saving = false;
                    edit.error = Some(error);
                }
                None => self.state.notice = Some(error),
            },
        }
    }
}

/// The command that loads `search`'s page.
fn search_command(search: &Search) -> Effect {
    Effect::Backend(Command::Discord(DiscordCommand::Search {
        place: search.place.clone(),
        query: search.query.clone(),
        sort: search.sort,
        offset: search.page * SEARCH_PAGE,
    }))
}
