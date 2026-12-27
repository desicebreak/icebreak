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

use crate::search_filters::pick::WindowSearchFiltersPick;
use chrono::{Datelike, NaiveDate};
use icebreak_app_state::AppState;
use icebreak_model::search::{self, Filter};

use icebreak_rune_kit::window::Window;

mod calendar;
mod dialog;
mod dialog_fields;
pub mod pick;
mod popout;
mod popout_view;
pub use icebreak_rune_kit::ui::search_suggest as suggest;

pub use dialog::view as dialog_view;
pub use icebreak_rune_kit::ui::search_filters::Chosen;
pub use icebreak_rune_kit::ui::search_filters::Face;
pub use icebreak_rune_kit::ui::search_filters::Field;
pub use icebreak_rune_kit::ui::search_filters::Filters;
pub use icebreak_rune_kit::ui::search_filters::capitalized;
pub use icebreak_rune_kit::ui::search_filters::parse;
pub use popout::first_lit;
pub use popout_view::{open_dialog, overlay as popout_view};
pub use suggest::{channels, people};

/// The most date rows, and options a field lists under it.
pub const DATES: usize = 4;
/// The kinds of date row, as Discord's dropdown names them.
pub const DATE_KINDS: [(Filter, &str); 3] = [
    (Filter::Before, icebreak_text::i18n::later("Before")),
    (Filter::After, icebreak_text::i18n::later("After")),
    (Filter::During, icebreak_text::i18n::later("During")),
];

/// Whether the box's search is in a server, where `in:` is a filter.
pub fn server_of(state: &AppState) -> Option<String> {
    state
        .search_place()
        .and_then(|place| icebreak_model::ids::split_server(&place).map(str::to_owned))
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

pub trait WindowSearchFilters {
    /// The dialog opens on what the box holds.
    fn open_filters(&mut self);
    /// Applies what the dialog's control did.
    fn filters_event(&mut self, event: Event);
    /// Apply Filters: the box takes what the dialog wrote, and searches;
    /// with nothing left the results close, as Discord's dialog does.
    fn apply_filters(&mut self);
}

impl WindowSearchFilters for Window {
    fn open_filters(&mut self) {
        let filters = Filters::of(&self.search_input.text, self.client.state());
        let ui = &mut self.areas.search;
        ui.filters = Some(filters);
        ui.query.replace_text(String::new());
        ui.open = false;
    }

    fn filters_event(&mut self, event: Event) {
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

    fn apply_filters(&mut self) {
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
