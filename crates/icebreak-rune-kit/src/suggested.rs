//! The sidebar's Suggested section: one or two channels of the open server
//! that are worth a look and would be missed, being further down. Which ones
//! is Icebreak's own choice, by how much Discord says this account uses each
//! (docs/client/navigation.md, "Suggested").

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use icebreak_app_state::AppState;
use icebreak_model::{chat::ChatRoom, ids};

use crate::{lists::Row, window::Window};

/// How many are suggested at most.
const MOST: usize = 2;
/// Rows this near the list's top are seen anyway.
const IN_SIGHT: usize = 10;
/// Where `layout.toml` keeps the channels dismissed.
const KEY: &str = "suggested_dismissed";

/// The channels to suggest among `rows`, the best first: unread, not muted,
/// out of sight and not in `dismissed`. One of `shown` stays while it's open,
/// though opening it read it, so nothing moves under the pointer.
pub(crate) fn pick(
    state: &AppState,
    rows: &[Row],
    forum_counts: &HashMap<String, (u64, u64)>,
    dismissed: &HashSet<String>,
    shown: &[String],
) -> Vec<Arc<ChatRoom>> {
    let scores = &state.channel_scores;
    if scores.is_empty() {
        return Vec::new();
    }
    let score = |room: &ChatRoom| {
        let (_, channel) = ids::split_room(&room.id)?;
        scores.get(channel).copied().filter(|score| *score > 0.0)
    };
    let mut found: Vec<(f32, &Arc<ChatRoom>)> = rows
        .iter()
        .skip(IN_SIGHT)
        .filter_map(|row| match row {
            Row::Room(room) => Some(room),
            _ => None,
        })
        .filter(|room| {
            let unread = room.unread > 0
                || room.mentions > 0
                || forum_counts.contains_key(&room.id)
                || (state.chosen() == Some(&room.id) && shown.contains(&room.id));
            unread && !room.voice && !room.muted && !room.locked && room.parent.is_none()
        })
        .filter(|room| !dismissed.contains(&room.id))
        .filter_map(|room| Some((score(room)?, room)))
        .collect();
    found.sort_by(|(a, _), (b, _)| b.total_cmp(a));
    found
        .into_iter()
        .take(MOST)
        .map(|(_, room)| Arc::clone(room))
        .collect()
}

/// The channels dismissed on this device.
pub(crate) fn dismissed(prefs: &crate::prefs::Prefs) -> HashSet<String> {
    prefs.value(KEY).unwrap_or_default()
}

/// Takes `room` out of Suggested for good.
pub fn dismiss(w: &mut Window, room: &str) {
    let kept = w.lists.dismiss(room);
    w.prefs.put(KEY, &kept);
}
