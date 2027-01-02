//! The sidebar's rows for the open place, as the iced sidebar lists them:
//! a server's pinned channels first, its categories (or Voice and Text
//! channels where its network has none), the voice channels this account
//! doesn't follow after them (the busy ones under "Active now" or all of
//! them once Show All is on), and what the list says when it has no rows.
use icebreak_model::capability::Capability;

use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    sync::Arc,
};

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
    forum_counts: &mut HashMap<String, (u64, u64)>,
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
            // Count before filtering or collapsing posts. The server badge
            // already includes these mentions, so only the forum row uses them.
            for id in &server.channels {
                if let Some(post) = rooms.get(id.as_str())
                    && (post.unread != 0 || post.mentions != 0)
                    && let Some(parent) = &post.parent
                    && rooms.get(parent.as_str()).is_some_and(|room| room.forum)
                {
                    let unread = u64::from(post.unread != 0);
                    if let Some(counts) = forum_counts.get_mut(parent) {
                        counts.0 += unread;
                        counts.1 += post.mentions;
                    } else {
                        forum_counts.insert(parent.clone(), (unread, post.mentions));
                    }
                }
            }
            for (forum, new) in &server.new_posts {
                forum_counts.entry(forum.clone()).or_default().0 += new;
            }
            movable = server_rows(
                state,
                rooms,
                &mut rows,
                &query,
                voice_all,
                server,
                &matches,
                forum_counts,
            );
        }
        Navigation::DirectMessages => {
            let mut listed: Vec<&Arc<ChatRoom>> = state
                .rooms
                .iter()
                .filter(|room| room.direct && matches(room))
                .collect();
            // Pinned DMs come first, in the order they were pinned.
            if !state.pinned.is_empty() {
                let mut pinned_pos: HashMap<&str, usize> =
                    HashMap::with_capacity(state.pinned.len());
                for (i, id) in state.pinned.iter().enumerate() {
                    pinned_pos.entry(id.as_str()).or_insert(i);
                }
                listed.sort_by_key(|room| {
                    pinned_pos
                        .get(room.id.as_str())
                        .copied()
                        .unwrap_or(usize::MAX)
                });
            }
            rows.extend(listed.into_iter().map(|room| Row::Room(Arc::clone(room))));
        }
        Navigation::Favorites => {
            rows.push(Row::Heading(tr("Favorites").to_owned()));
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
        .any(|row| matches!(row, Row::Room(_) | Row::VoiceToggle(_) | Row::Category(..)))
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
    forum_counts: &HashMap<String, (u64, u64)>,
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
    let voice_ids: HashSet<&str> = voice_section.iter().map(|room| room.id.as_str()).collect();
    let mut listed: Vec<&Arc<ChatRoom>> = server
        .channels
        .iter()
        .filter_map(|id| rooms.get(id.as_str()).copied())
        .filter(|room| matches(room))
        .filter(|room| voice_ids.is_empty() || !voice_ids.contains(room.id.as_str()))
        .collect();
    // The channels pinned to the top, each with its threads.
    let mut in_pinned = 0;
    if !server.pinned.is_empty() {
        let mut pinned_pos: HashMap<&str, usize> = HashMap::with_capacity(server.pinned.len());
        for (i, id) in server.pinned.iter().enumerate() {
            pinned_pos.entry(id.as_str()).or_insert(i);
        }
        let pinned_at = |room: &ChatRoom| match (
            pinned_pos.get(room.id.as_str()).copied(),
            room.parent
                .as_deref()
                .and_then(|parent| pinned_pos.get(parent).copied()),
        ) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        listed.sort_by_key(|room| pinned_at(room).unwrap_or(usize::MAX));
        in_pinned = listed
            .iter()
            .take_while(|room| pinned_at(room).is_some())
            .count();
    }
    let categories = if server.discord && query.is_empty() {
        state.directory_of(&server.id).categories(&server.id)
    } else {
        Vec::new()
    };
    let all_pinned = in_pinned == listed.len();
    let mut next = 0;
    let empty_heading =
        |c: &icebreak_model::chat::ListedCategory| Row::Category(c.name.clone(), c.id.clone());
    let mut category = None;
    let (mut listed_text, mut listed_voice) = (false, false);
    let mut movable = rows.len()..rows.len();
    for (index, room) in listed.into_iter().enumerate() {
        if index == in_pinned {
            movable.start = rows.len();
        }
        if index == 0 && in_pinned > 0 {
            rows.push(Row::Heading(tr("Pinned channels").to_owned()));
        }
        if index >= in_pinned {
            let heading = if room.capabilities.contains(Capability::Categories) {
                let current = (room.category_id.as_deref(), room.category.as_str());
                (category.replace(current) != Some(current) && !room.category.is_empty())
                    .then(|| room.category.clone())
            } else if room.voice && !listed_voice {
                listed_voice = true;
                Some(tr("Voice channels").to_owned())
            } else if !room.voice && !listed_text {
                listed_text = true;
                Some(tr("Text channels").to_owned())
            } else {
                None
            };
            let id = room.category_id.as_deref();
            if let Some(name) = heading {
                let row = match id {
                    Some(id) if room.capabilities.contains(Capability::Categories) => {
                        if let Some(offset) = categories[next..].iter().position(|c| c.id == id) {
                            rows.extend(
                                categories[next..next + offset]
                                    .iter()
                                    .filter(|c| c.empty)
                                    .map(empty_heading),
                            );
                            next += offset + 1;
                        }
                        Row::Category(name, id.to_owned())
                    }
                    _ => Row::Heading(name),
                };
                rows.push(row);
            }
            if query.is_empty()
                && id.is_some_and(|id| state.folded_categories.contains(id))
                && state.chosen() != Some(&room.id)
                && !forum_counts.contains_key(&room.id)
                && room.unread == 0
                && room.mentions == 0
                && room.people.is_empty()
                && !(state.voice.active() && state.voice.room.as_deref() == Some(&room.id))
            {
                continue;
            }
        }
        rows.push(Row::Room(Arc::clone(room)));
        push_people(state, room, rows);
    }
    if all_pinned {
        movable.start = rows.len();
    }
    rows.extend(
        categories[next..]
            .iter()
            .filter(|c| c.empty)
            .map(empty_heading),
    );
    movable.end = rows.len();
    movable.start = movable.start.min(movable.end);
    if unfollowed.is_empty() {
        return movable;
    }
    // Open, each channel under its category's name; folded, "Active now"
    // over the busy ones alone.
    if !voice_section.is_empty() && !voice_open {
        rows.push(Row::Heading(tr("Active now").to_owned()));
    }
    let mut under: Option<&str> = None;
    for room in voice_section {
        if voice_open && !room.category.is_empty() && under != Some(room.category.as_str()) {
            under = Some(room.category.as_str());
            rows.push(Row::Heading(room.category.clone()));
        }
        rows.push(Row::Room(Arc::clone(room)));
        push_people(state, room, rows);
    }
    // A search shows them all, with no button to fold them.
    if query.is_empty() {
        rows.push(Row::VoiceToggle(voice_open));
    }
    movable
}

/// The rows of who is in the voice channel `room`, under its own. In the call
/// this account is in they stand in the call's order, itself first, and a
/// caller the network hasn't listed yet shows too.
fn push_people(state: &AppState, room: &Arc<ChatRoom>, rows: &mut Vec<Row>) {
    if !room.voice {
        return;
    }
    let mut push = |id: &str| rows.push(Row::Person(Arc::clone(room), id.to_owned()));
    let voice = &state.voice;
    let callers = if voice.active() && voice.room.as_deref() == Some(room.id.as_str()) {
        voice.participants.as_slice()
    } else {
        &[]
    };
    if callers.is_empty() {
        for person in &room.people {
            push(&person.id);
        }
        return;
    }
    let mut people_index: HashMap<&str, usize> = HashMap::with_capacity(room.people.len());
    for (i, person) in room.people.iter().enumerate() {
        people_index.entry(person.id.as_str()).or_insert(i);
    }
    let mut caller_ids: HashSet<&str> = HashSet::with_capacity(callers.len() * 2);
    for caller in callers {
        caller_ids.insert(caller.person.as_str());
        caller_ids.insert(caller.id.as_str());
        let idx = match (
            people_index.get(caller.person.as_str()).copied(),
            people_index.get(caller.id.as_str()).copied(),
        ) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        push(idx.map_or(caller.person.as_str(), |i| room.people[i].id.as_str()));
    }
    for person in &room.people {
        if !caller_ids.contains(person.id.as_str()) {
            push(&person.id);
        }
    }
}
