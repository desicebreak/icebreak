//! What a popout row does when taken, and the keys that step through the
//! rows: the box's words and caret change, a search runs, a place opens.

use crate::search_filters::WindowSearchFilters;
use chrono::NaiveDate;
use icebreak_app_state::{Action, PlaceAction};
use icebreak_discord_proto::search;
use rune::{KeyEvent, Tx};

use super::popout::{Row, Shown, first_lit, flat, shown};
use icebreak_rune_kit::window::Window;

pub trait WindowSearchFiltersPick {
    /// What the popout shows now.
    fn popout(&self) -> Option<Shown>;
    /// Puts `before` and `after` in the box, the caret between them.
    fn put_search(&mut self, before: String, after: &str);
    /// The box's search runs, and the popout steps aside until the words
    /// change.
    fn run_search(&mut self, text: String);
    /// A row taken, by its place among them all.
    fn pick_search_row(&mut self, index: usize, tx: &mut Tx);
    /// A day of the calendar, put in the box in place of what's typed.
    fn pick_search_day(&mut self, day: NaiveDate);
    /// Up, Down, Enter and Escape in the box while the popout has rows.
    fn search_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool;
}

impl WindowSearchFiltersPick for Window {
    fn popout(&self) -> Option<Shown> {
        let ui = &self.areas.search;
        if !ui.open {
            return None;
        }
        let state = self.client.state();
        let history = state
            .search_place()
            .and_then(|place| ui.history.get(&place))
            .map_or(&[][..], Vec::as_slice);
        shown(
            &self.search_input.text,
            self.search_input.focus,
            state,
            history,
        )
    }

    fn put_search(&mut self, before: String, after: &str) {
        let text: String = format!("{before}{after}")
            .chars()
            .take(search::MAX_LENGTH)
            .collect();
        let caret = before.len().min(text.len());
        self.search_input.replace_text(text);
        self.search_input.anchor = caret;
        self.search_input.focus = caret;
    }

    fn run_search(&mut self, text: String) {
        let ui = &mut self.areas.search;
        ui.hidden = true;
        ui.lit = None;
        let query = text.trim().to_owned();
        if query.is_empty() {
            self.dispatch(Action::Place(PlaceAction::Search(String::new())));
            return;
        }
        crate::header::close_side_panels(self);
        if self.client.state().pins.is_some() {
            self.dispatch(Action::ShowPins(false));
        }
        self.dispatch(Action::Place(PlaceAction::Search(query)));
    }

    fn pick_search_row(&mut self, index: usize, tx: &mut Tx) {
        tx.focus_when_shown("search/input", false);
        let Some(shown) = self.popout() else { return };
        let Some(row) = flat(&shown).get(index).map(|row| (*row).clone()) else {
            return;
        };
        let text = self.search_input.text.clone();
        let caret = self.search_input.focus.min(text.len());
        let (put, search_now) = match row {
            Row::SearchFor(_) => {
                self.run_search(text);
                return;
            }
            Row::Key { key, .. } => {
                let before = &text[..caret];
                let space = if before.is_empty() || before.ends_with(' ') {
                    ""
                } else {
                    " "
                };
                (
                    (format!("{before}{space}{key} "), text[caret..].trim_start()),
                    false,
                )
            }
            Row::Turn {
                at, filter, value, ..
            } => (
                (
                    format!("{}{} {value} ", &text[..at.start], filter.key()),
                    text[at.end..].trim_start(),
                ),
                false,
            ),
            Row::Answer { at, value, .. } => (
                (
                    format!("{} {value} ", &text[..at.start]),
                    text[at.end..].trim_start(),
                ),
                true,
            ),
            Row::History(query) => {
                self.search_input.replace_text(query.clone());
                self.run_search(query);
                return;
            }
            Row::Jump { id, .. } => {
                // There to go, as the quick switcher's Enter: the search
                // ends, the place opens.
                self.search_input.replace_text(String::new());
                self.areas.search.open = false;
                self.dispatch(Action::Place(PlaceAction::Search(String::new())));
                self.dispatch(Action::SwitchTo(id));
                tx.focus_when_shown("composer", false);
                return;
            }
            Row::MoreFilters | Row::AddFilters => {
                self.open_filters();
                return;
            }
        };
        let (before, after) = (put.0, put.1.to_owned());
        self.put_search(before, &after);
        if search_now {
            let text = self.search_input.text.clone();
            self.run_search(text);
        } else {
            self.areas.search.lit = first_lit(self.popout().as_ref());
        }
    }

    fn pick_search_day(&mut self, day: NaiveDate) {
        let Some(Shown::Calendar { at }) = self.popout() else {
            return;
        };
        let text = self.search_input.text.clone();
        let before = format!("{} {} ", &text[..at.start], day.format("%Y-%m-%d"));
        self.put_search(before, text[at.end..].trim_start());
        let text = self.search_input.text.clone();
        self.run_search(text);
    }

    fn search_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        use rune::Key;
        let Some(shown) = self.popout() else {
            return false;
        };
        let count = flat(&shown).len();
        let ui = &mut self.areas.search;
        match event.key {
            Key::Down | Key::Up if count > 0 => {
                let by = if event.key == Key::Down { 1 } else { -1 };
                let count = count as i32;
                let lit = match ui.lit {
                    Some(lit) => (lit as i32 + by).rem_euclid(count),
                    None if by > 0 => 0,
                    None => count - 1,
                };
                ui.lit = Some(lit as usize);
                true
            }
            Key::Enter => match ui.lit {
                Some(index) => {
                    self.pick_search_row(index, tx);
                    true
                }
                None => false,
            },
            Key::Escape => {
                ui.hidden = true;
                ui.open = false;
                true
            }
            _ => false,
        }
    }
}
