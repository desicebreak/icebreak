//! What the rail and the sidebar list, worked out from the core's rooms
//! and servers only when they change (`AppState::list_changes`) or another
//! place opens, rather than on every frame. Rows share the core's rooms by
//! `Arc`.

use std::{collections::HashMap, sync::Arc};

use icebreak_core::{
    application::{AppState, Navigation},
    chat::ChatRoom,
};

/// One row of the sidebar: a category's heading or a room.
pub enum Row {
    Heading(String),
    /// A Discord category's heading, with its room id.
    Category(String, String),
    Room(Arc<ChatRoom>),
    /// What the list says when it has no rows.
    Empty(&'static str),
    /// Show All, or Hide Voice Channels while they all show.
    VoiceToggle(bool),
}

#[derive(Default)]
pub struct Lists {
    /// What the lists were made from.
    made_from: Option<(u64, Navigation)>,
    /// The open place's rows, in order.
    pub rows: Vec<Row>,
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
        if self.made_from.as_ref().is_some_and(|(version, place)| {
            *version == state.list_changes && *place == state.navigation
        }) {
            return false;
        }
        self.made_from = Some((state.list_changes, state.navigation.clone()));
        let rooms: HashMap<&str, &Arc<ChatRoom>> = state
            .rooms
            .iter()
            .map(|room| (room.id.as_str(), room))
            .collect();
        let listing = crate::sidebar_rows::rows(state, &rooms, &self.query, self.voice_all);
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
