//! Where what another app shared into Icebreak may go: a phone's "Share to"
//! list, ranked as the quick switcher ranks places.

use icebreak_model::chat::{ChatRoom, REQUESTS, SPAM};

use super::{
    AppState,
    place_search::{Only, Ranking, found},
};

/// The most places listed; typing finds the others.
const SHOWN: usize = 50;

impl AppState {
    /// The conversations this account may write in that match `query`, the
    /// likeliest first. Voice channels stay out, as choosing one could join
    /// it, and so do forums, whose posts need a title. With `files`, only
    /// those that take attachments.
    pub fn share_places(&self, query: &str, files: bool) -> Vec<&ChatRoom> {
        let places = self
            .rooms
            .iter()
            .map(std::sync::Arc::as_ref)
            .filter(|room| {
                !room.voice
                    && !room.forum
                    && !room.locked
                    && !room.request
                    && room.category != REQUESTS
                    && room.category != SPAM
                    && (!files || room.can_attach)
                    && self.writable(room)
            });
        let ranking = Ranking::new(self);
        let query = query.trim().to_lowercase();
        if !query.is_empty() {
            let (only, query) = Only::of(&query, false);
            let mut listed = found(
                places.map(|room| (ranking.room(room, only, query), room)),
                |room| &room.name,
            );
            listed.truncate(SHOWN);
            return listed;
        }
        let places: Vec<&ChatRoom> = places.collect();
        // Those opened or used lately, then the rest as the lists have them.
        let mut listed = ranking.unsearched(places.iter().copied(), &[]);
        let room_left = SHOWN.saturating_sub(listed.len());
        let rest: Vec<&ChatRoom> = places
            .into_iter()
            .filter(|room| !listed.iter().any(|shown| shown.id == room.id))
            .take(room_left)
            .collect();
        listed.extend(rest);
        listed
    }
}
