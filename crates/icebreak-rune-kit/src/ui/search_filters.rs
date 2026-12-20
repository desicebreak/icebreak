//! State the window keeps between frames for `view/search_filters`.

use crate::ui::search_suggest::{self as suggest, channels, people};
use chrono::NaiveDate;
use chrono::{Datelike, TimeZone};
use icebreak_core::application::AppState;
use icebreak_core::discord;
use icebreak_core::icebreak_discord::search;
use icebreak_core::icebreak_discord::search::Filter;

/// How a person's or channel's row looks.
#[derive(Clone, Debug, PartialEq)]
pub enum Face {
    Person {
        name: String,
        username: String,
        avatar: Option<String>,
    },
    Channel {
        name: String,
    },
    Word,
}

/// A value chosen for a field: what the box holds, and what shows.
#[derive(Clone, Debug)]
pub struct Chosen {
    pub value: String,
    pub label: String,
    pub face: Option<Face>,
}

/// Which field's list is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    From,
    In,
    Has,
    Mentions,
    AuthorType,
    Pinned,
    /// A date row's kind, or its day.
    Kind(usize),
    Day(usize),
}

impl Field {
    /// The fields whose list has a box to type in.
    pub fn typed(self) -> bool {
        matches!(
            self,
            Self::From | Self::In | Self::Has | Self::Mentions | Self::AuthorType
        )
    }

    pub fn key(self) -> String {
        match self {
            Self::From => "from".into(),
            Self::In => "in".into(),
            Self::Has => "has".into(),
            Self::Mentions => "mentions".into(),
            Self::AuthorType => "author".into(),
            Self::Pinned => "pinned".into(),
            Self::Kind(row) => format!("kind{row}"),
            Self::Day(row) => format!("day{row}"),
        }
    }
}

/// The dialog's fields, the box's words, and what's open in it.
#[derive(Clone)]
pub struct Filters {
    pub from: Vec<Chosen>,
    pub mentions: Vec<Chosen>,
    pub channels: Vec<Chosen>,
    pub has: Vec<String>,
    pub authors: Vec<String>,
    pub pinned: Option<bool>,
    pub dates: Vec<(Filter, NaiveDate)>,
    pub words: String,
    /// The filters as the dialog opened on them, for Apply.
    pub initial: String,
    pub open: Option<Field>,
    pub month: (i32, u32),
    pub too_long: bool,
}

impl Filters {
    /// The fields `text` fills: each filter's answers, the dates as days,
    /// the rest as words. A key without an answer goes, as Discord's
    /// dialog leaves it out.
    pub fn of(text: &str, state: &AppState) -> Self {
        let query = parse(text, state);
        let today = chrono::Local::now().date_naive();
        let mut filters = Self {
            from: Vec::new(),
            mentions: Vec::new(),
            channels: Vec::new(),
            has: Vec::new(),
            authors: Vec::new(),
            pinned: None,
            dates: Vec::new(),
            words: String::new(),
            initial: String::new(),
            open: None,
            month: (today.year(), today.month()),
            too_long: false,
        };
        let mut words = Vec::new();
        for token in &query.tokens {
            let typed = text[token.start..token.end].trim();
            match &token.kind {
                search::Kind::Text => words.extend(typed.split_whitespace()),
                search::Kind::Key(_) => {}
                search::Kind::Answer(filter, answer) => match filter {
                    Filter::From => filters.from.push(suggest::person(state, typed)),
                    Filter::Mentions => filters.mentions.push(suggest::person(state, typed)),
                    Filter::In => filters.channels.push(suggest::channel(state, typed)),
                    Filter::Has => filters.has.push(typed.to_owned()),
                    Filter::AuthorType => filters.authors.push(typed.to_owned()),
                    Filter::Pinned => filters.pinned = Some(typed.eq_ignore_ascii_case("true")),
                    Filter::Before | Filter::After | Filter::During => {
                        if let Some(day) = day_of(*filter, typed, answer) {
                            filters.dates.push((*filter, day));
                        }
                    }
                    // Typed only, which the dialog doesn't show: kept
                    // with the words.
                    Filter::LinkFrom | Filter::FileType | Filter::FileName => {
                        words.push(&text[token.start - filter.key().len()..token.end]);
                    }
                },
            }
        }
        filters.words = words.join(" ");
        filters.initial = filters.filters_text(true);
        filters
    }

    /// The filters as the box writes them, in Discord's order.
    pub fn filters_text(&self, server: bool) -> String {
        fn chosen(values: &[Chosen]) -> impl Iterator<Item = &str> {
            values.iter().map(|chosen| chosen.value.as_str())
        }
        fn each<'v>(
            parts: &mut Vec<String>,
            filter: Filter,
            values: impl IntoIterator<Item = &'v str>,
        ) {
            for value in values {
                parts.push(format!("{} {value}", filter.key()));
            }
        }
        let mut parts = Vec::new();
        each(&mut parts, Filter::From, chosen(&self.from));
        each(&mut parts, Filter::Mentions, chosen(&self.mentions));
        if server {
            each(&mut parts, Filter::In, chosen(&self.channels));
        }
        each(&mut parts, Filter::Has, self.has.iter().map(String::as_str));
        for (filter, day) in &self.dates {
            parts.push(format!("{} {}", filter.key(), day.format("%Y-%m-%d")));
        }
        each(
            &mut parts,
            Filter::AuthorType,
            self.authors.iter().map(String::as_str),
        );
        if let Some(pinned) = self.pinned {
            parts.push(format!("pinned: {pinned}"));
        }
        parts.join(" ")
    }

    /// The search Apply writes: the filters, then the words.
    pub fn search_text(&self, server: bool) -> String {
        format!("{} {}", self.filters_text(server), self.words)
            .trim()
            .to_owned()
    }

    /// How many filters are set, as Clear Filters counts them.
    pub fn count(&self, server: bool) -> usize {
        self.from.len()
            + self.mentions.len()
            + if server { self.channels.len() } else { 0 }
            + self.has.len()
            + self.dates.len()
            + self.authors.len()
            + usize::from(self.pinned.is_some())
    }

    /// Whether Apply has something to write: the filters differ from those
    /// the dialog opened on.
    pub fn changed(&self, server: bool) -> bool {
        self.filters_text(server) != self.initial
    }

    /// What the open field offers for what's typed in it: those not
    /// chosen yet.
    pub fn options(&self, state: &AppState, server: Option<&str>, typed: &str) -> Vec<Chosen> {
        let typed = typed.trim();
        let listed = |names: &[&str], chosen: &[String]| {
            names
                .iter()
                .filter(|name| {
                    name.starts_with(&typed.to_lowercase())
                        && !chosen.iter().any(|old| old == *name)
                })
                .map(|name| Chosen {
                    value: (*name).to_owned(),
                    label: capitalized(name),
                    face: None,
                })
                .take(OPTIONS)
                .collect()
        };
        let not_chosen = |found: Vec<(String, Face)>, chosen: &[Chosen]| {
            found
                .into_iter()
                .filter(|(value, _)| !chosen.iter().any(|old| old.value == *value))
                .map(|(value, face)| Chosen {
                    label: suggest::face_label(&face, &value),
                    value,
                    face: Some(face),
                })
                .take(OPTIONS)
                .collect()
        };
        match self.open {
            Some(Field::From) => not_chosen(people(state, typed, OPTIONS * 2), &self.from),
            Some(Field::Mentions) => not_chosen(people(state, typed, OPTIONS * 2), &self.mentions),
            Some(Field::In) => server.map_or_else(Vec::new, |server| {
                not_chosen(channels(state, server, typed, OPTIONS * 2), &self.channels)
            }),
            Some(Field::Has) => listed(&search::HAS.map(|(name, _)| name), &self.has),
            Some(Field::AuthorType) => {
                listed(&search::AUTHOR_TYPES.map(|(name, _)| name), &self.authors)
            }
            _ => Vec::new(),
        }
    }
}

pub const OPTIONS: usize = 8;

/// `text` read as the box reads it: anyone named counts as someone, as
/// the client's people are those it has met; a channel must be one of the
/// server's.
pub fn parse(text: &str, state: &AppState) -> search::Query {
    struct Here<'a> {
        server: Option<&'a str>,
        rooms: &'a [std::sync::Arc<icebreak_core::chat::ChatRoom>],
    }
    impl search::Context for Here<'_> {
        fn has_channels(&self) -> bool {
            self.server.is_some()
        }
        fn channels_named(&self, name: &str) -> Vec<String> {
            self.rooms
                .iter()
                .filter(|room| {
                    !room.direct
                        && room.name == name
                        && discord::parse_room(&room.id).map(|(server, _)| server) == self.server
                })
                .map(|room| room.id.clone())
                .collect()
        }
        fn person(&self, _: &search::Who) -> Option<String> {
            Some(String::new())
        }
    }
    let place = state.search_place();
    let here = Here {
        server: place.as_deref().and_then(discord::parse_server),
        rooms: &state.rooms,
    };
    search::Query::parse(text, &here, &chrono::Local::now())
}

pub fn capitalized(word: &str) -> String {
    let mut letters = word.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

/// A date answer as a day: as typed when it's one, else the day its
/// snowflakes start (the day before an `after:`'s).
pub fn day_of(filter: Filter, typed: &str, answer: &search::Answer) -> Option<NaiveDate> {
    if let Ok(day) = NaiveDate::parse_from_str(typed, "%Y-%m-%d") {
        return Some(day);
    }
    let search::Answer::Dates { min, max } = answer else {
        return None;
    };
    let day = |snowflake: u64| {
        let ms = (snowflake >> 22) + 1_420_070_400_000;
        chrono::Local
            .timestamp_millis_opt(ms as i64)
            .single()
            .map(|at| at.date_naive())
    };
    match filter {
        Filter::Before => max.and_then(day),
        Filter::After => min.and_then(day).and_then(|day| day.pred_opt()),
        _ => min.and_then(day),
    }
}
