//! What the rail and the sidebar list, worked out from the core's rooms
//! and servers only when they change (`AppState::list_changes`) or another
//! place opens, rather than on every frame. Rows share the core's rooms by
//! `Arc`.

use std::{
    collections::HashMap,
    hash::{Hash, Hasher},
    sync::Arc,
};

use icebreak_app_state::{AppState, Navigation};
use icebreak_model::chat::ChatRoom;

/// One row of the sidebar: a category's heading or a room.
pub enum Row {
    Heading(String),
    /// A Discord category's heading, with its room id.
    Category(String, String),
    Room(Arc<ChatRoom>),
    /// Someone in the voice channel above, by user id.
    Person(Arc<ChatRoom>, String),
    /// What the list says when it has no rows.
    Empty(&'static str),
    /// Show All, or Hide Voice Channels while they all show.
    VoiceToggle(bool),
}

#[derive(Default)]
pub struct Lists {
    /// What the lists were made from.
    made_from: Option<(u64, Navigation)>,
    categories_at: u64,
    selected: Option<String>,
    voice_room: Option<String>,
    /// Who is in the call this account is in, whose rows follow the call.
    callers: u64,
    /// The open place's rows, in order.
    pub rows: Vec<Row>,
    /// Unread posts and mentions, counted once when rebuilding the list.
    pub forum_counts: HashMap<String, (u64, u64)>,
    /// The places one may drag: each movable category and channel, and the
    /// place of each row.
    pub places: Places,
    /// The DM filter or the search that narrows the rows, and whether the
    /// open server lists all its voice channels.
    query: String,
    voice_all: bool,
}

impl Lists {
    /// Makes the lists again when the rooms, the servers or the open place
    /// changed.
    pub fn follow(&mut self, state: &AppState) -> bool {
        // An open room stays visible under a collapsed category, even
        // when switching rooms doesn't change the underlying room list.
        let folded = !state.folded_categories.is_empty()
            && matches!(state.navigation, Navigation::Server(_));
        let voice = state
            .voice
            .active()
            .then_some(state.voice.room.as_deref())
            .flatten();
        let callers = callers(state);
        if self.made_from.as_ref().is_some_and(|(version, place)| {
            *version == state.list_changes
                && *place == state.navigation
                && self.categories_at == state.category_changes
                && self.callers == callers
                && (!folded
                    || (self.selected.as_deref() == state.chosen()
                        && self.voice_room.as_deref() == voice))
        }) {
            return false;
        }
        self.categories_at = state.category_changes;
        self.callers = callers;
        if folded {
            self.selected = state.chosen().map(str::to_owned);
            self.voice_room = voice.map(str::to_owned);
        }
        self.made_from = Some((state.list_changes, state.navigation.clone()));
        let rooms: HashMap<&str, &Arc<ChatRoom>> = state
            .rooms
            .iter()
            .map(|room| (room.id.as_str(), room))
            .collect();
        self.forum_counts.clear();
        let listing = crate::sidebar_rows::rows(
            state,
            &rooms,
            &self.query,
            self.voice_all,
            &mut self.forum_counts,
        );
        self.places = if self.query.is_empty() {
            Places::of(&listing.rows, listing.movable)
        } else {
            Places::default()
        };
        self.rows = listing.rows;
        true
    }

    /// Narrows the rows by `query` and lists all voice channels or not;
    /// true when that changed what the rows are made from.
    pub fn options(&mut self, query: &str, voice_all: bool) -> bool {
        if self.query == query && self.voice_all == voice_all {
            return false;
        }
        query.clone_into(&mut self.query);
        self.voice_all = voice_all;
        self.made_from = None;
        true
    }
}

/// The call this account is in and who is in it, as one number, so a frame
/// in which nobody came or left allocates nothing.
fn callers(state: &AppState) -> u64 {
    let mut hasher = std::hash::DefaultHasher::new();
    if state.voice.active() {
        state.voice.room.hash(&mut hasher);
        for person in &state.voice.participants {
            person.person.hash(&mut hasher);
        }
    }
    hasher.finish()
}

/// The rows that may be dragged to move a channel or category, in order,
/// by room id, and which place each row is.
#[derive(Default)]
pub struct Places {
    pub ids: Vec<String>,
    pub of_row: Vec<Option<usize>>,
}

impl Places {
    /// The places among `rows`, those of `movable` that aren't threads.
    fn of(rows: &[Row], movable: std::ops::Range<usize>) -> Self {
        let mut places = Self::default();
        if movable.is_empty() {
            return places;
        }
        places.of_row = vec![None; rows.len()];
        for index in movable {
            let id = match &rows[index] {
                Row::Category(_, id) => id,
                Row::Room(room) if room.parent.is_none() && !room.direct => &room.id,
                _ => continue,
            };
            places.of_row[index] = Some(places.ids.len());
            places.ids.push(id.clone());
        }
        places
    }
}
