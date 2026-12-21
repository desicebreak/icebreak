//! The sidebar's rows for the open place, as the iced sidebar lists them:
//! a server's pinned channels first, its categories (or Voice and Text
//! channels where its network has none), the voice channels this account
//! doesn't follow after them (the busy ones under "ACTIVE NOW" or all of
//! them once Show All is on), and what the list says when it has no rows.
use icebreak_model::capability::Capability;

use std::{collections::HashMap, ops::Range, sync::Arc};

use icebreak_app_state::{AppState, Navigation};
use icebreak_model::chat::ChatRoom;
use icebreak_text::i18n::tr;

use crate::lists::Row;

/// The rows, and which of them are the channels and categories one may drag:
/// those after the pinned channels and before the voice channels left over.
pub struct Listing {
    pub rows: Vec<Row>,
    pub movable: Range<usize>,
}

pub fn rows(
    state: &AppState,
    rooms: &HashMap<&str, &Arc<ChatRoom>>,
    query: &str,
    voice_all: bool,
) -> Listing {
    let query = query.to_lowercase();
    let matches = |room: &ChatRoom| query.is_empty() || room.name.to_lowercase().contains(&query);
    let mut rows = Vec::new();
    let mut movable = 0..0;
    match &state.navigation {
        Navigation::Server(id) => {
            let Some(server) = state.servers.iter().find(|server| server.id == *id) else {
                return Listing {
                    rows,
                    movable: 0..0,
                };
            };
            movable = server_rows(state, rooms, &mut rows, &query, voice_all, server, &matches);
        }
        Navigation::DirectMessages => {
            rows.push(Row::Heading(tr("Direct Messages").to_uppercase()));
            let mut listed: Vec<&Arc<ChatRoom>> = state
                .rooms
                .iter()
                .filter(|room| room.direct && matches(room))
                .collect();
            // Pinned DMs come first, in the order they were pinned.
            listed.sort_by_key(|room| {
                state
                    .pinned
                    .iter()
                    .position(|id| *id == room.id)
                    .unwrap_or(usize::MAX)
            });
            rows.extend(listed.into_iter().map(|room| Row::Room(Arc::clone(room))));
        }
        Navigation::Favorites => {
            rows.push(Row::Heading(tr("Favorites").to_uppercase()));
            rows.extend(
                state
                    .rooms_in(&Navigation::Favorites)
                    .filter(|room| matches(room))
                    .filter_map(|room| rooms.get(room.id.as_str()))
                    .map(|room| Row::Room(Arc::clone(room))),
            );
        }
    }
    if !rows
        .iter()
        .any(|row| matches!(row, Row::Room(_) | Row::VoiceToggle(_)))
    {
        let navigation = &state.navigation;
        rows.push(Row::Empty(if *navigation == Navigation::Favorites {
            tr("No Favorites yet. Right-click a Discord channel or DM to add one.")
        } else if state.rooms_in(navigation).next().is_some() {
            tr("No matching conversations.")
        } else if *navigation == Navigation::DirectMessages {
            tr("No direct messages yet. Existing DMs appear here after syncing.")
        } else {
            tr("No channels in this server that you can see.")
        }));
    }
    Listing { rows, movable }
}

#[allow(
    clippy::too_many_arguments,
    reason = "one pass over a server's channels"
)]
fn server_rows(
    state: &AppState,
    rooms: &HashMap<&str, &Arc<ChatRoom>>,
    rows: &mut Vec<Row>,
    query: &str,
    voice_all: bool,
    server: &icebreak_model::chat::ChatServer,
    matches: &dyn Fn(&ChatRoom) -> bool,
) -> Range<usize> {
    let voice_open = !query.is_empty() || voice_all;
    let unfollowed: Vec<&Arc<ChatRoom>> = state
        .unfollowed_voice(&state.navigation)
        .filter(|room| matches(room))
        .filter_map(|room| rooms.get(room.id.as_str()).copied())
        .collect();
    let voice_section: Vec<&Arc<ChatRoom>> = unfollowed
        .iter()
        .copied()
        .filter(|room| voice_open || !room.people.is_empty())
        .collect();
    let mut listed: Vec<&Arc<ChatRoom>> = server
        .channels
        .iter()
        .filter_map(|id| rooms.get(id.as_str()).copied())
        .filter(|room| matches(room))
        .filter(|room| !voice_section.iter().any(|moved| moved.id == room.id))
        .collect();
    // The channels pinned to the top, each with its threads.
    let pinned_at = |room: &ChatRoom| {
        server
            .pinned
            .iter()
            .position(|id| *id == room.id || room.parent.as_ref() == Some(id))
    };
    let mut in_pinned = 0;
    if !server.pinned.is_empty() {
        listed.sort_by_key(|room| pinned_at(room).unwrap_or(usize::MAX));
        in_pinned = listed
            .iter()
            .take_while(|room| pinned_at(room).is_some())
            .count();
    }
    let mut category: Option<&str> = None;
    let (mut listed_text, mut listed_voice) = (false, false);
    let mut movable = rows.len()..rows.len();
    for (index, room) in listed.into_iter().enumerate() {
        if index == in_pinned {
            movable.start = rows.len();
        }
        if index == 0 && in_pinned > 0 {
            rows.push(Row::Heading(tr("PINNED CHANNELS").to_owned()));
        }
        if index >= in_pinned {
            let heading = if room.capabilities.contains(Capability::Categories) {
                (category.replace(room.category.as_str()) != Some(room.category.as_str())
                    && !room.category.is_empty())
                .then(|| room.category.to_uppercase())
            } else if room.voice && !listed_voice {
                listed_voice = true;
                Some(tr("VOICE CHANNELS").to_owned())
            } else if !room.voice && !listed_text {
                listed_text = true;
                Some(tr("TEXT CHANNELS").to_owned())
            } else {
                None
            };
            let id = room.category_id.as_deref();
            rows.extend(heading.map(|name| match id {
                Some(id) if room.capabilities.contains(Capability::Categories) => {
                    Row::Category(name, id.to_owned())
                }
                _ => Row::Heading(name),
            }));
        }
        rows.push(Row::Room(Arc::clone(room)));
    }
    movable.end = rows.len();
    movable.start = movable.start.min(movable.end);
    if unfollowed.is_empty() {
        return movable;
    }
    // Open, each channel under its category's name; folded, "ACTIVE NOW"
    // over the busy ones alone.
    if !voice_section.is_empty() && !voice_open {
        rows.push(Row::Heading(tr("ACTIVE NOW").to_owned()));
    }
    let mut under: Option<&str> = None;
    for room in voice_section {
        if voice_open && !room.category.is_empty() && under != Some(room.category.as_str()) {
            under = Some(room.category.as_str());
            rows.push(Row::Heading(room.category.to_uppercase()));
        }
        rows.push(Row::Room(Arc::clone(room)));
    }
    // A search shows them all, with no button to fold them.
    if query.is_empty() {
        rows.push(Row::VoiceToggle(voice_open));
    }
    movable
}
