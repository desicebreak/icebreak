//! Search: the popout under the header's box and the Filters dialog.

use crate::search_filters::pick::WindowSearchFiltersPick;
use rune::{El, Tx};

use crate::search_filters;
use icebreak_rune_kit::layer::Layer;
use icebreak_rune_kit::window::Window;

/// How many searches a place keeps.
const HISTORY: usize = 5;

/// True when this area closed something at `layer`: the dialog, then the
/// popout.
pub fn escape(w: &mut Window, layer: Layer) -> bool {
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
pub fn sync(w: &mut Window, tx: &mut Tx) -> bool {
    leave_panel(w, tx);
    w.sync_search(tx)
}

/// A panel beside the conversation that closes puts the keys back in the
/// composer. Left alone they'd go to the nearest control, which is the search
/// box, and its popout would open.
fn leave_panel(w: &mut Window, tx: &mut Tx) {
    let state = w.client.state();
    let beside = w.inbox_ui.open
        || state.search_shown().is_some()
        || state.new_thread().is_some()
        || state.aside.is_some()
        || state.thread_list().is_some()
        || state.pins.is_some();
    let was = std::mem::replace(&mut w.areas.search.beside, beside);
    if was && !beside && !w.fingers() && !w.search_input.focused {
        tx.focus("composer", false);
    }
}

/// Pushes this area's overlays over the workspace.
pub fn overlays(w: &Window, out: &mut Vec<El>) {
    out.extend(search_filters::popout_view(w));
    out.extend(search_filters::dialog_view(w));
}

pub trait WindowAreaSearch {
    /// The popout opens and closes with the box's keys, and each search that
    /// starts is kept in its place's history.
    fn sync_search(&mut self, tx: &Tx) -> bool;
}

impl WindowAreaSearch for Window {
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
