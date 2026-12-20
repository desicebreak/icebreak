//! Discord's Filters dialog for a search, and the popout under the header's
//! search box. The dialog reads the box's filters into fields: From, In (in
//! a server), Has, Mentions, dates (up to four of Before, After or During
//! a day), Author Type and Pinned, each but Pinned taking several. Apply
//! Filters, lit once something changed, writes them back as Discord's
//! client does (from, mentions, in, has, dates, author type, pinned, then
//! the words) and searches, or with nothing left closes the results; Clear
//! Filters empties the fields. A filter that would take the search past 512
//! characters isn't added: "Unable to add filter".
//!
//! The state is the `search` area's ([`crate::area::search`]); the dialog's
//! view is [`dialog`], the popout's [`popout`].

use chrono::{Datelike, NaiveDate, TimeZone};
use icebreak_core::{
    application::AppState,
    discord,
    icebreak_discord::search::{self, Filter},
};

use crate::window::Window;

mod calendar;
mod dialog;
mod dialog_fields;
mod pick;
mod popout;
mod popout_view;
mod suggest;

pub use dialog::view as dialog_view;
pub use popout::first_lit;
pub use popout_view::{open_dialog, overlay as popout_view};
pub(crate) use suggest::{channels, people};

/// The most date rows, and options a field lists under it.
pub(crate) const DATES: usize = 4;
const OPTIONS: usize = 8;
/// The kinds of date row, as Discord's dropdown names them.
pub(crate) const DATE_KINDS: [(Filter, &str); 3] = [
    (Filter::Before, "Before"),
    (Filter::After, "After"),
    (Filter::During, "During"),
];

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
    pub(crate) value: String,
    pub(crate) label: String,
    pub(crate) face: Option<Face>,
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
    fn typed(self) -> bool {
        matches!(
            self,
            Self::From | Self::In | Self::Has | Self::Mentions | Self::AuthorType
        )
    }

    pub(crate) fn key(self) -> String {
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
    pub(crate) from: Vec<Chosen>,
    pub(crate) mentions: Vec<Chosen>,
    pub(crate) channels: Vec<Chosen>,
    pub(crate) has: Vec<String>,
    pub(crate) authors: Vec<String>,
    pub(crate) pinned: Option<bool>,
    pub(crate) dates: Vec<(Filter, NaiveDate)>,
    words: String,
    /// The filters as the dialog opened on them, for Apply.
    initial: String,
    pub(crate) open: Option<Field>,
    pub(crate) month: (i32, u32),
    pub(crate) too_long: bool,
}

/// `text` read as the box reads it: anyone named counts as someone, as
/// the client's people are those it has met; a channel must be one of the
/// server's.
pub(crate) fn parse(text: &str, state: &AppState) -> search::Query {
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

/// Whether the box's search is in a server, where `in:` is a filter.
pub(crate) fn server_of(state: &AppState) -> Option<String> {
    state
        .search_place()
        .and_then(|place| discord::parse_server(&place).map(str::to_owned))
}

impl Filters {
    /// The fields `text` fills: each filter's answers, the dates as days,
    /// the rest as words. A key without an answer goes, as Discord's
    /// dialog leaves it out.
    pub(crate) fn of(text: &str, state: &AppState) -> Self {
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
    pub(crate) fn filters_text(&self, server: bool) -> String {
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
    pub(crate) fn search_text(&self, server: bool) -> String {
        format!("{} {}", self.filters_text(server), self.words)
            .trim()
            .to_owned()
    }

    /// How many filters are set, as Clear Filters counts them.
    pub(crate) fn count(&self, server: bool) -> usize {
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
    pub(crate) fn changed(&self, server: bool) -> bool {
        self.filters_text(server) != self.initial
    }

    /// What the open field offers for what's typed in it: those not
    /// chosen yet.
    pub(crate) fn options(
        &self,
        state: &AppState,
        server: Option<&str>,
        typed: &str,
    ) -> Vec<Chosen> {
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

pub(crate) fn capitalized(word: &str) -> String {
    let mut letters = word.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

/// A date answer as a day: as typed when it's one, else the day its
/// snowflakes start (the day before an `after:`'s).
fn day_of(filter: Filter, typed: &str, answer: &search::Answer) -> Option<NaiveDate> {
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

/// What the dialog's controls do.
#[derive(Clone, Debug)]
pub enum Event {
    /// A field's list opens, or closes again.
    Toggle(Field),
    /// One of the open field's options taken, or a chosen one let go.
    Add(usize),
    Remove(Field, usize),
    Pinned(usize),
    DateKind(usize, usize),
    Day(usize, NaiveDate),
    Month(i32),
    AddDate,
    RemoveDate(usize),
    Clear,
    /// "Back to editing", after a filter too long for the search.
    Back,
}

impl Window {
    /// The dialog opens on what the box holds.
    pub(crate) fn open_filters(&mut self) {
        let filters = Filters::of(&self.search_input.text, self.client.state());
        let ui = &mut self.areas.search;
        ui.filters = Some(filters);
        ui.query.replace_text(String::new());
        ui.open = false;
    }

    /// Applies what the dialog's control did.
    pub(crate) fn filters_event(&mut self, event: Event) {
        let state = self.client.state();
        let server = server_of(state);
        let ui = &mut self.areas.search;
        let typed = ui.query.text.clone();
        let Some(filters) = ui.filters.as_mut() else {
            return;
        };
        let before = filters.clone();
        match event {
            Event::Toggle(field) => {
                filters.open = (filters.open != Some(field)).then_some(field);
                ui.query.replace_text(String::new());
                if let Some(Field::Day(row)) = filters.open
                    && let Some((_, day)) = filters.dates.get(row)
                {
                    filters.month = (day.year(), day.month());
                }
            }
            Event::Add(index) => {
                let options = filters.options(state, server.as_deref(), &typed);
                if let (Some(chosen), Some(field)) = (options.into_iter().nth(index), filters.open)
                {
                    match field {
                        Field::From => filters.from.push(chosen),
                        Field::Mentions => filters.mentions.push(chosen),
                        Field::In => filters.channels.push(chosen),
                        Field::Has => filters.has.push(chosen.value),
                        Field::AuthorType => filters.authors.push(chosen.value),
                        _ => {}
                    }
                    ui.query.replace_text(String::new());
                }
            }
            Event::Remove(field, index) => {
                fn take<T>(values: &mut Vec<T>, index: usize) {
                    if index < values.len() {
                        values.remove(index);
                    }
                }
                match field {
                    Field::From => take(&mut filters.from, index),
                    Field::Mentions => take(&mut filters.mentions, index),
                    Field::In => take(&mut filters.channels, index),
                    Field::Has => take(&mut filters.has, index),
                    Field::AuthorType => take(&mut filters.authors, index),
                    _ => {}
                }
            }
            Event::Pinned(index) => {
                filters.pinned = Some(index == 0);
                filters.open = None;
            }
            Event::DateKind(row, kind) => {
                if let (Some(date), Some((filter, _))) =
                    (filters.dates.get_mut(row), DATE_KINDS.get(kind))
                {
                    date.0 = *filter;
                }
                filters.open = None;
            }
            Event::Day(row, day) => {
                if let Some(date) = filters.dates.get_mut(row) {
                    date.1 = day;
                }
                filters.open = None;
            }
            Event::Month(by) => {
                let (year, month) = filters.month;
                let months = year * 12 + month as i32 - 1 + by;
                filters.month = (months.div_euclid(12), months.rem_euclid(12) as u32 + 1);
            }
            Event::AddDate => {
                if filters.dates.len() < DATES {
                    filters
                        .dates
                        .push((Filter::Before, chrono::Local::now().date_naive()));
                }
            }
            Event::RemoveDate(row) => {
                if row < filters.dates.len() {
                    filters.dates.remove(row);
                }
                filters.open = None;
            }
            Event::Clear => {
                let words = std::mem::take(&mut filters.words);
                let initial = std::mem::take(&mut filters.initial);
                *filters = Filters::of("", state);
                filters.words = words;
                filters.initial = initial;
            }
            Event::Back => filters.too_long = false,
        }
        // A filter that takes the search past Discord's longest goes again.
        let longer = filters.search_text(server.is_some());
        if longer.chars().count() > search::MAX_LENGTH
            && longer.len() > before.search_text(server.is_some()).len()
        {
            *filters = Filters {
                too_long: true,
                open: filters.open,
                ..before
            };
        }
    }

    /// Apply Filters: the box takes what the dialog wrote, and searches;
    /// with nothing left the results close, as Discord's dialog does.
    pub(crate) fn apply_filters(&mut self) {
        let server = server_of(self.client.state()).is_some();
        let Some(filters) = self.areas.search.filters.take() else {
            return;
        };
        let text = filters.search_text(server);
        self.search_input.replace_text(text.clone());
        self.run_search(text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dialog_reads_the_box_and_writes_it_back_in_discords_order() {
        let state = AppState::default();
        let text = "plan pinned: true has: link from: bob after: 2026-11-02 notes fileType: pdf has: -file";
        let filters = Filters::of(text, &state);
        assert_eq!(filters.has, ["link", "-file"]);
        assert_eq!(filters.pinned, Some(true));
        assert_eq!(filters.dates.len(), 1);
        assert_eq!(filters.words, "plan notes fileType: pdf");
        assert_eq!(filters.count(false), 5);
        assert_eq!(
            filters.search_text(false),
            "from: bob has: link has: -file after: 2026-11-02 pinned: true plan notes fileType: pdf"
        );
        // Unchanged, Apply stays off.
        assert!(!filters.changed(true));
    }
}
