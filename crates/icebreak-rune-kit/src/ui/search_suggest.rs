//! The people and channels a search's words may name.

use icebreak_app_state::AppState;
use icebreak_text::mention;

use crate::ui::search_filters::{Chosen, Face};

/// The people `word` may name, by username, as the composer's `@` finds
/// them: the place's members and authors, and those the member search
/// found.
pub fn people(state: &AppState, word: &str, most: usize) -> Vec<(String, Face)> {
    let mut candidates: Vec<mention::Candidate> = state
        .mention_candidates()
        .into_iter()
        .filter(|candidate| !candidate.group && candidate.username.is_some())
        .collect();
    // A one-to-one DM's other person, by the username their profile gives,
    // else by id, which Discord takes as well.
    if let Some(room) = state.selected_room().filter(|room| room.direct)
        && let Some(person) = &room.person
    {
        let username = [&state.panel_profile, &state.profile]
            .into_iter()
            .flatten()
            .find(|view| view.profile.id == *person && !view.profile.handle.is_empty())
            .map_or_else(
                || {
                    icebreak_model::ids::sender_of(person)
                        .unwrap_or(person)
                        .to_owned()
                },
                |view| view.profile.handle.clone(),
            );
        if !candidates
            .iter()
            .any(|candidate| candidate.username.as_deref() == Some(username.as_str()))
        {
            candidates.push(mention::Candidate {
                name: room.name.clone(),
                username: Some(username),
                mention: String::new(),
                avatar: room.avatar.clone(),
                color: None,
                group: false,
                channel: false,
                voice: false,
            });
        }
    }
    mention::matching(&candidates, word, most)
        .into_iter()
        .filter_map(|candidate| {
            let username = candidate.username.clone()?;
            Some((
                username.clone(),
                Face::Person {
                    name: candidate.name.clone(),
                    username,
                    avatar: candidate.avatar.clone(),
                },
            ))
        })
        .collect()
}

/// The server's channels, voice channels and threads whose names hold
/// `word`, as `in:` writes them; with nothing typed, the open one first.
pub fn channels(state: &AppState, server: &str, word: &str, most: usize) -> Vec<(String, Face)> {
    let word = word
        .trim_start_matches('#')
        .trim_matches('"')
        .to_lowercase();
    let mut found: Vec<_> = state
        .rooms
        .iter()
        .filter(|room| {
            !room.direct
                && !room.locked
                && !room.forum
                && icebreak_model::ids::split_room(&room.id).map(|(guild, _)| guild) == Some(server)
                && room.name.to_lowercase().contains(&word)
        })
        .collect();
    if word.is_empty()
        && let Some(open) = found
            .iter()
            .position(|room| state.selected.as_deref() == Some(room.id.as_str()))
    {
        let open = found.remove(open);
        found.insert(0, open);
    }
    found
        .into_iter()
        .take(most)
        .map(|room| {
            (
                in_channel(&room.name, room.parent.is_some()),
                Face::Channel {
                    name: room.name.clone(),
                },
            )
        })
        .collect()
}

/// A channel as the box fills it in after `in:`, as Discord's client
/// writes it: its name in quotes when it has a space, a quote or a
/// backslash, those escaped, and `#` first unless it's a thread.
pub fn in_channel(name: &str, thread: bool) -> String {
    let name = if name.contains([' ', '"', '\\']) {
        format!("\"{}\"", name.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        name.to_owned()
    };
    if thread { name } else { format!("#{name}") }
}

/// `from:` or `mentions:` as typed: someone the place knows, by
/// username, or as written.
pub(super) fn person(state: &AppState, typed: &str) -> Chosen {
    let known = people(state, typed, 10)
        .into_iter()
        .find(|(value, _)| value.eq_ignore_ascii_case(typed));
    match known {
        Some((value, face)) => Chosen {
            label: face_label(&face, &value),
            value,
            face: Some(face),
        },
        None => Chosen {
            value: typed.to_owned(),
            label: typed.to_owned(),
            face: None,
        },
    }
}

/// `in:` as typed, by the channel's name.
pub(super) fn channel(state: &AppState, typed: &str) -> Chosen {
    let name = typed
        .trim_start_matches('#')
        .trim_matches('"')
        .replace("\\\"", "\"")
        .replace("\\\\", "\\");
    let known = state
        .rooms
        .iter()
        .any(|room| room.name == name && !room.direct);
    Chosen {
        value: typed.to_owned(),
        label: name.clone(),
        face: known.then_some(Face::Channel { name }),
    }
}

pub(super) fn face_label(face: &Face, value: &str) -> String {
    match face {
        Face::Person { name, .. } | Face::Channel { name, .. } => name.clone(),
        Face::Word => value.to_owned(),
    }
}
