//! Search: the popout under the header's box and the Filters dialog.

use std::collections::HashMap;

use icebreak_core::chat::SearchSort;
use rune::{El, TextEdit, Tx};

use super::Layer;
use crate::{view::search_filters, window::Window};

/// How many searches a place keeps.
const HISTORY: usize = 5;

/// What this area keeps between frames.
#[derive(Default)]
pub struct Ui {
    /// The popout shows: the box has the keys.
    pub open: bool,
    /// The popout steps aside until the box's words change.
    pub hidden: bool,
    /// The row lit, by its place among them all.
    pub lit: Option<usize>,
    /// The month a date filter's calendar shows, once changed.
    pub month: Option<(i32, u32)>,
    /// The Filters dialog, while it's open.
    pub filters: Option<search_filters::Filters>,
    /// What's typed in the dialog's open field.
    pub query: TextEdit,
    /// Each place's searches, newest first.
    pub history: HashMap<String, Vec<String>>,
    /// The box's words and focus last frame.
    told: String,
    was_focused: bool,
    /// `history` was read from `layout.json`.
    loaded: bool,
    /// The search last kept in `history`.
    recorded: Option<(String, String, SearchSort, u32)>,
}

/// True when this area closed something at `layer`: the dialog, then the
/// popout.
pub(super) fn escape(w: &mut Window, layer: Layer) -> bool {
    let ui = &mut w.areas.search;
    match layer {
        Layer::Dialog => match ui.filters.as_mut() {
            Some(filters) if filters.too_long => {
                filters.too_long = false;
                true
            }
            Some(_) => {
                ui.filters = None;
                true
            }
            None => false,
        },
        Layer::Menu if ui.open => {
            ui.open = false;
            ui.hidden = true;
            true
        }
        _ => false,
    }
}

/// True when this area changed what the view shows.
pub(super) fn sync(w: &mut Window, tx: &Tx) -> bool {
    w.sync_search(tx)
}

/// Pushes this area's overlays over the workspace.
pub(super) fn overlays(w: &Window, out: &mut Vec<El>) {
    out.extend(search_filters::popout_view(w));
    out.extend(search_filters::dialog_view(w));
}

impl Window {
    /// The popout opens and closes with the box's keys, and each search that
    /// starts is kept in its place's history.
    fn sync_search(&mut self, tx: &Tx) -> bool {
        if !self.areas.search.loaded {
            self.areas.search.loaded = true;
            self.areas.search.history = self.prefs.get("search_history").unwrap_or_default();
        }
        let focused = self.search_input.focused;
        let ui = &mut self.areas.search;
        let mut changed = false;
        if self.search_input.text != ui.told {
            ui.told.clone_from(&self.search_input.text);
            ui.hidden = false;
            changed = true;
        }
        if focused && !ui.was_focused {
            ui.hidden = false;
        }
        ui.was_focused = focused;
        let open = if focused {
            !ui.hidden && ui.filters.is_none()
        } else {
            ui.open && ui.filters.is_none() && tx.focus_within("search/popout")
        };
        let moved = changed;
        if open != ui.open {
            ui.open = open;
            changed = true;
        }
        if !open && ui.lit.take().is_some() {
            changed = true;
        }
        if open && moved {
            let lit = search_filters::first_lit(self.popout().as_ref());
            self.areas.search.lit = lit;
        }
        let state = self.client.state();
        if let Some(search) = state.search.as_ref().filter(|search| search.loading) {
            let key = (
                search.place.clone(),
                search.query.clone(),
                search.sort,
                search.page,
            );
            if self.areas.search.recorded.as_ref() != Some(&key) {
                let (place, query, ..) = key.clone();
                self.areas.search.recorded = Some(key);
                let kept = self.areas.search.history.entry(place).or_default();
                if remember(kept, &query) {
                    self.prefs.put("search_history", &self.areas.search.history);
                }
            }
        }
        changed
    }
}

/// `query` put in `kept`, newest first: one already there goes first, one
/// that goes on from the newest takes its place, and five at most are kept;
/// whether that changed it.
fn remember(kept: &mut Vec<String>, query: &str) -> bool {
    let query = query.trim();
    if query.is_empty() || kept.first().is_some_and(|newest| newest == query) {
        return false;
    }
    if let Some(at) = kept.iter().position(|old| old == query) {
        let old = kept.remove(at);
        kept.insert(0, old);
    } else if kept
        .first()
        .is_some_and(|newest| query.starts_with(newest.as_str()))
    {
        query.clone_into(&mut kept[0]);
    } else {
        kept.insert(0, query.to_owned());
        kept.truncate(HISTORY);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_keeps_five_newest_first() {
        let mut kept = Vec::new();
        for query in ["a", "b", "c", "d", "e", "f"] {
            remember(&mut kept, query);
        }
        assert_eq!(kept, ["f", "e", "d", "c", "b"]);
        remember(&mut kept, "c");
        assert_eq!(kept[0], "c");
        // Going on from the newest replaces it.
        remember(&mut kept, "cat");
        assert_eq!(kept[0], "cat");
        assert_eq!(kept.len(), 5);
        // Nothing changed, nothing to keep.
        assert!(!remember(&mut kept, "cat"));
        assert!(!remember(&mut kept, "  "));
    }
}
