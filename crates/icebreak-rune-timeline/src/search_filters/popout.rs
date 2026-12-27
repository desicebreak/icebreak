//! The popout under the header's search box, as Discord's opens while the
//! box has the keys. With the box empty: its Filters (from, in for a
//! server, has, mentions) and the place's History, with a button that
//! clears it. With words typed: Search for them first, then the people and
//! channels the word under the caret may be, three of each; without any,
//! the Filters. After a filter's key: that filter's answers, ten at most
//! with the first lit, or for a date a calendar.
//!
//! Up and Down light a row and wrap, Enter takes the lit row or searches,
//! a click takes one. A filter, or a person or channel for the word, goes
//! into the box; an answer, a day or a history row searches at once.

use icebreak_text::i18n::tr;
use std::ops::Range;

use icebreak_app_state::{AppState, Place};
use icebreak_model::search::{self, Filter};

use super::{Face, channels, parse, people};

/// How many answers a filter offers, and how many people or channels the
/// word under the caret may be, of each.
const ANSWERS: usize = 10;
const SUGGESTED: usize = 3;

/// What the popout shows.
pub enum Shown {
    Rows(Vec<Group>),
    /// A date filter's calendar, its day put in place of `at`.
    Calendar {
        at: Range<usize>,
    },
}

/// Rows under a heading; History's heading has the button that clears it.
pub struct Group {
    pub(super) heading: Option<&'static str>,
    pub(super) clears: bool,
    pub(super) rows: Vec<Row>,
}

#[derive(Clone, Debug)]
pub enum Row {
    /// Search for what's typed.
    SearchFor(String),
    /// A filter's key, put in at the caret.
    Key {
        key: &'static str,
        label: &'static str,
        hint: &'static str,
    },
    /// The word under the caret, `at`, made `filter`'s answer.
    Turn {
        at: Range<usize>,
        filter: Filter,
        value: String,
        face: Face,
    },
    /// A filter's answer in place of what's typed after its key, `at`.
    Answer {
        at: Range<usize>,
        value: String,
        face: Face,
    },
    History(String),
    /// The Filters dialog: More filters at the Filters' end, or Add search
    /// filters before the people and channels a word may be.
    MoreFilters,
    AddFilters,
    /// A place the word names, to jump to instead of searching for
    /// messages: a conversation or a server.
    Jump {
        id: String,
        name: String,
        detail: &'static str,
        avatar: Option<String>,
    },
}

/// What the caret is in: an empty box, words, or a filter's answer, by
/// where that answer runs (from its key's end) and what's typed of it.
enum Mode {
    Empty,
    Words(Range<usize>),
    Answer(Filter, Range<usize>, String),
}

fn mode(text: &str, caret: usize, query: &search::Query) -> Mode {
    if text.trim().is_empty() {
        return Mode::Empty;
    }
    let caret = caret.min(text.len());
    // The last key before the caret, with nothing but one word after it.
    let key = query
        .tokens
        .iter()
        .rev()
        .find(|token| matches!(token.kind, search::Kind::Key(_)) && token.end <= caret);
    if let Some(token) = key
        && let search::Kind::Key(filter) = token.kind
    {
        let typed = text[token.end..caret].trim_start();
        if !typed.contains(char::is_whitespace) {
            let end = text[caret..]
                .find(char::is_whitespace)
                .map_or(text.len(), |at| caret + at);
            return Mode::Answer(filter, token.end..end, typed.to_owned());
        }
    }
    let start = text[..caret]
        .char_indices()
        .rfind(|&(_, character)| character.is_whitespace())
        .map_or(0, |(at, character)| at + character.len_utf8());
    let end = text[caret..]
        .find(char::is_whitespace)
        .map_or(text.len(), |at| caret + at);
    Mode::Words(start..end)
}

/// What the popout shows for the box's text and caret, in `state`'s
/// place, with the place's `history`.
pub fn shown(text: &str, caret: usize, state: &AppState, history: &[String]) -> Option<Shown> {
    let place = state.search_place()?;
    let server = icebreak_model::ids::split_server(&place).map(str::to_owned);
    let query = parse(text, state);
    let groups = match mode(text, caret, &query) {
        Mode::Empty => {
            let mut groups = vec![filters(server.is_some())];
            if !history.is_empty() {
                groups.push(Group {
                    heading: Some(tr("History")),
                    clears: true,
                    rows: history.iter().cloned().map(Row::History).collect(),
                });
            }
            groups
        }
        Mode::Words(at) => words(text, at, state, server.as_deref()),
        Mode::Answer(filter, at, typed) => {
            if matches!(filter, Filter::Before | Filter::After | Filter::During) {
                return Some(Shown::Calendar { at });
            }
            let (heading, found) = answers(filter, &typed, state, server.as_deref());
            if found.is_empty() {
                return None;
            }
            vec![Group {
                heading,
                clears: false,
                rows: found
                    .into_iter()
                    .map(|(value, face)| Row::Answer {
                        at: at.clone(),
                        value,
                        face,
                    })
                    .collect(),
            }]
        }
    };
    Some(Shown::Rows(groups))
}

/// Words typed: the places they name, Search for them, and the filters
/// the word under the caret may be the answer of.
fn words(text: &str, at: Range<usize>, state: &AppState, server: Option<&str>) -> Vec<Group> {
    let mut groups = Vec::new();
    // The places the word names, to jump to, before the search of what's
    // typed, as Discord's box offers its suggestions first.
    let jumps: Vec<Row> = state
        .search_suggestions(text[at.clone()].trim())
        .iter()
        .map(|place| match place {
            Place::Room(room) => Row::Jump {
                id: room.id.clone(),
                name: room.name.clone(),
                detail: if room.direct {
                    tr("Direct message")
                } else {
                    tr("Channel")
                },
                avatar: room.direct.then(|| room.avatar.clone()).flatten(),
            },
            Place::Server(server) => Row::Jump {
                id: server.id.clone(),
                name: server.name.clone(),
                detail: tr("Server"),
                avatar: server.icon.clone(),
            },
        })
        .collect();
    if !jumps.is_empty() {
        groups.push(Group {
            heading: Some(tr("Jump to")),
            clears: false,
            rows: jumps,
        });
    }
    groups.push(Group {
        heading: None,
        clears: false,
        rows: vec![Row::SearchFor(text.trim().to_owned())],
    });
    let word = text[at.clone()].trim_start_matches(['@', '#']);
    let mut suggested = Vec::new();
    if !word.is_empty() {
        let found = people(state, word, SUGGESTED);
        let turn = |filter: Filter, (value, face): &(String, Face)| Row::Turn {
            at: at.clone(),
            filter,
            value: value.clone(),
            face: face.clone(),
        };
        let lists = [
            (tr("From User"), Filter::From, found.clone()),
            (
                tr("In Channel"),
                Filter::In,
                server
                    .map(|server| channels(state, server, word, SUGGESTED))
                    .unwrap_or_default(),
            ),
            (tr("Mentions User"), Filter::Mentions, found),
        ];
        for (heading, filter, found) in lists {
            if !found.is_empty() {
                suggested.push(Group {
                    heading: Some(heading),
                    clears: false,
                    rows: found.iter().map(|found| turn(filter, found)).collect(),
                });
            }
        }
    }
    if suggested.is_empty() {
        groups.push(filters(server.is_some()));
    } else {
        groups.push(Group {
            heading: None,
            clears: false,
            rows: vec![Row::AddFilters],
        });
    }
    groups.extend(suggested);
    groups
}

/// The Filters group: only those the place has (`in:` in a server).
fn filters(server: bool) -> Group {
    let mut rows = vec![Row::Key {
        key: "from:",
        label: tr("From a specific user"),
        hint: tr("user"),
    }];
    if server {
        rows.push(Row::Key {
            key: "in:",
            label: tr("Sent in a specific channel"),
            hint: tr("channel"),
        });
    }
    rows.push(Row::Key {
        key: "has:",
        label: tr("Includes a specific type of data"),
        hint: tr("link, embed or file"),
    });
    rows.push(Row::Key {
        key: "mentions:",
        label: tr("Mentions a specific user"),
        hint: tr("user"),
    });
    rows.push(Row::MoreFilters);
    Group {
        heading: Some(tr("Filters")),
        clears: false,
        rows,
    }
}

type Answers = (Option<&'static str>, Vec<(String, Face)>);

/// A filter's answers for what's typed of it, under their heading.
fn answers(filter: Filter, typed: &str, state: &AppState, server: Option<&str>) -> Answers {
    let listed = |names: &[&str]| {
        // A `-` first negates, and stays.
        let (not, typed) = match typed.strip_prefix('-') {
            Some(typed) => ("-", typed),
            None => ("", typed),
        };
        let typed = typed.to_lowercase();
        names
            .iter()
            .filter(|name| name.starts_with(&typed))
            .map(|name| (format!("{not}{name}"), Face::Word))
            .collect::<Vec<_>>()
    };
    match filter {
        Filter::From | Filter::Mentions => {
            let word = typed.trim_start_matches('@');
            let mut found = Vec::new();
            if "me".starts_with(&word.to_lowercase()) {
                found.push(("@me".to_owned(), Face::Word));
            }
            found.extend(people(state, word, ANSWERS));
            found.truncate(ANSWERS);
            let heading = if filter == Filter::From {
                tr("From User")
            } else {
                tr("Mentions User")
            };
            (Some(heading), found)
        }
        Filter::In => (
            Some(tr("In Channel")),
            server
                .map(|server| channels(state, server, typed, ANSWERS))
                .unwrap_or_default(),
        ),
        Filter::Has => (
            Some(tr("Message Contains")),
            listed(&search::HAS.map(|(name, _)| name)),
        ),
        Filter::AuthorType => (None, listed(&search::AUTHOR_TYPES.map(|(name, _)| name))),
        Filter::Pinned => (None, listed(&["true", "false"])),
        _ => (None, Vec::new()),
    }
}

/// The rows one after another, as the keys step through them.
pub(super) fn flat(shown: &Shown) -> Vec<&Row> {
    match shown {
        Shown::Rows(groups) => groups.iter().flat_map(|group| &group.rows).collect(),
        Shown::Calendar { .. } => Vec::new(),
    }
}

/// The row lit as the popout changes: the first of a filter's answers,
/// else none.
pub fn first_lit(shown: Option<&Shown>) -> Option<usize> {
    match shown? {
        Shown::Rows(groups) => groups
            .first()
            .and_then(|group| group.rows.first())
            .is_some_and(|row| matches!(row, Row::Answer { .. }))
            .then_some(0),
        Shown::Calendar { .. } => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode_of(text: &str, caret: usize) -> Mode {
        let state = AppState::default();
        mode(text, caret, &parse(text, &state))
    }

    #[test]
    fn the_caret_picks_the_popouts_mode() {
        assert!(matches!(mode_of("", 0), Mode::Empty));
        assert!(matches!(mode_of("   ", 2), Mode::Empty));
        assert!(
            matches!(mode_of("from:", 5), Mode::Answer(Filter::From, at, typed) if at == (5..5) && typed.is_empty())
        );
        assert!(
            matches!(mode_of("has: lin plan", 7), Mode::Answer(Filter::Has, at, typed) if at == (4..8) && typed == "li")
        );
        assert!(matches!(mode_of("from: carol hi", 14), Mode::Words(at) if at == (12..14)));
    }

    #[test]
    fn listed_answers_keep_a_negation() {
        let state = AppState::default();
        let (heading, found) = answers(Filter::Has, "-li", &state, None);
        assert_eq!(heading, Some(tr("Message Contains")));
        let values: Vec<_> = found.iter().map(|(value, _)| value.as_str()).collect();
        assert_eq!(values, ["-link"]);
        let (_, found) = answers(Filter::From, "m", &state, None);
        assert_eq!(found.first().map(|(value, _)| value.as_str()), Some("@me"));
    }
}
