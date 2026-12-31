//! Telling the core which conversations the sidebar shows, so the likeliest
//! to open next load before anyone points at one
//! (docs/client/navigation.md).

use crate::{lists::Row, window::Window};
use icebreak_app_state::Action;
use std::{ops::Range, sync::Arc};

impl Window {
    /// The sidebar shows the rows in `range`.
    pub(crate) fn rows_in_view(&mut self, range: Range<usize>) {
        self.areas.server_admin.peek.in_view = range;
        self.rooms_in_view();
    }

    /// Says which conversations the sidebar shows, or showed last: a phone's
    /// is a swipe away while a conversation covers it. Called as it scrolls,
    /// and as its rows change, which may leave the same ones in view.
    pub fn rooms_in_view(&mut self) {
        let range = self.areas.server_admin.peek.in_view.clone();
        // The list may have got shorter since.
        let end = range.end.min(self.lists.rows.len());
        let rows = self.lists.rows.get(range.start..end).unwrap_or_default();
        let rooms: Vec<_> = rows
            .iter()
            .filter_map(|row| match row {
                Row::Room(room) => Some(Arc::clone(room)),
                _ => None,
            })
            .collect();
        self.client.dispatch(Action::RoomsInView(rooms));
    }
}
