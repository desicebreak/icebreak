//! The categories of a server's channel list folding shut and open, which
//! their headings and their menus both do, kept for the next start.

use std::collections::{BTreeMap, BTreeSet};

use icebreak_app_state::{Action, Navigation};

use crate::{lists::Row, window::Window};

type Folds = BTreeMap<String, BTreeSet<String>>;

pub trait WindowCategoryFolds {
    /// Folds what was folded when the window last ran.
    fn restore_category_folds(&mut self);
    /// Folds a category of the open server shut, or opens it.
    fn fold_category(&mut self, id: &str, fold: bool);
    /// Folds every category of the open server shut, or opens them.
    fn fold_categories(&mut self, fold: bool);
    /// Whether every category the open server lists is folded.
    fn categories_folded(&self) -> bool;
}

impl WindowCategoryFolds for Window {
    fn restore_category_folds(&mut self) {
        if let Some(saved) = self.prefs.value::<Folds>("collapsed") {
            publish(self, saved);
        }
    }

    fn fold_category(&mut self, id: &str, fold: bool) {
        keep(self, |folded| {
            if fold {
                folded.insert(id.to_owned());
            } else {
                folded.remove(id);
            }
        });
    }

    fn fold_categories(&mut self, fold: bool) {
        let listed: Vec<String> = listed(self).map(str::to_owned).collect();
        keep(self, |folded| {
            for id in listed {
                if fold {
                    folded.insert(id);
                } else {
                    folded.remove(&id);
                }
            }
        });
    }

    fn categories_folded(&self) -> bool {
        let folded = &self.client.state().folded_categories;
        listed(self).all(|id| folded.contains(id))
    }
}

/// The categories the open server's channel list has.
fn listed(w: &Window) -> impl Iterator<Item = &str> {
    w.lists.rows.iter().filter_map(|row| match row {
        Row::Category(_, id) => Some(id.as_str()),
        _ => None,
    })
}

/// Changes the open server's folds, and keeps them.
fn keep(w: &mut Window, change: impl FnOnce(&mut BTreeSet<String>)) {
    let Navigation::Server(server) = &w.client.state().navigation else {
        return;
    };
    let mut saved = w.prefs.value::<Folds>("collapsed").unwrap_or_default();
    let folded = saved.entry(server.clone()).or_default();
    change(folded);
    if folded.is_empty() {
        saved.remove(server);
    }
    w.prefs.set_value("collapsed", &saved);
    publish(w, saved);
}

fn publish(w: &mut Window, saved: Folds) {
    // Older layouts also store non-channel section headings in this map.
    let ids = saved
        .into_values()
        .flatten()
        .filter(|id| icebreak_model::ids::split_room(id).is_some())
        .collect();
    w.dispatch(Action::FoldedCategories(ids));
}
