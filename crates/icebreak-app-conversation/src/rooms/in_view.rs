//! Which of the conversations the sidebar shows are likeliest to open next,
//! to have loaded before anyone points at one (docs/client/navigation.md).

use super::RoomsHelpers;
use crate::prelude::*;
use crate::*;
use icebreak_app_state::state::place_search::frecency;
use icebreak_model::ids;
use std::{cmp::Reverse, sync::Arc};

/// The most that are worth asking for: the backend loads the first few.
const MOST: usize = 6;

#[doc(hidden)]
pub trait RoomsInViewActions {
    /// The sidebar shows `rooms`, in this order.
    fn rooms_in_view(&mut self, rooms: Vec<Arc<ChatRoom>>) -> Vec<Effect>;
    /// Whether `room` opens on messages that can load ahead of it.
    fn loads_ahead(&self, room: &ChatRoom) -> bool;
}

impl RoomsInViewActions for Application {
    fn rooms_in_view(&mut self, rooms: Vec<Arc<ChatRoom>>) -> Vec<Effect> {
        if self.state.preview || !self.state.discord().online {
            return vec![];
        }
        // How much each is used, which Discord's settings count.
        let mut effects = self.ask_places_used();
        let now = icebreak_text::clock::now_ms();
        let used = &self.state.places_used.uses;
        let mut likely: Vec<_> = rooms
            .iter()
            .filter(|room| self.loads_ahead(room) && !room.request)
            .filter_map(|room| {
                let used = ids::split_room(&room.id)
                    .and_then(|(_, channel)| used.get(channel))
                    .map_or(0, |uses| frecency(uses, now));
                let unread = room.unread > 0 && !room.muted;
                let likely = room.mentions > 0 || unread || used > 0;
                // A server lists channels nobody here opens; DMs are listed
                // by when they were last written in, so the first count.
                (likely || room.direct).then_some((room.mentions > 0, unread, used, room))
            })
            .collect();
        // Stable: what's listed first stays first among equals.
        likely.sort_by_key(|(mentioned, unread, used, _)| Reverse((*mentioned, *unread, *used)));
        let rooms = likely
            .into_iter()
            .take(MOST)
            .map(|(.., room)| (room.id.clone(), self.marker_of(room)))
            .collect();
        effects.push(Effect::Backend(Command::Room(
            RoomCommand::PrefetchInView { rooms },
        )));
        effects
    }

    fn loads_ahead(&self, room: &ChatRoom) -> bool {
        room.network == Network::Discord
            && !(room.voice || room.forum || room.locked)
            && self.state.chosen() != Some(room.id.as_str())
    }
}
