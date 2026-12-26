//! The server rail: what it lists (`rail.rs`), the folders' opening and a
//! server or folder being dragged to another place.

#[cfg(feature = "plugins")]
use crate::plugins::column::WindowPluginsColumn;
#[cfg(not(feature = "plugins"))]
use icebreak_rune_plugins_ui::look::WindowPluginsLook;
use std::collections::BTreeSet;

use icebreak_app_state::Action;
use rune::{El, Tx};

use icebreak_rune_kit::layer::Layer;
use icebreak_rune_kit::window::Window;

/// The rail has no Escape of its own: Rune cancels a drag by itself.
pub fn escape(_w: &mut Window, _layer: Layer) -> bool {
    false
}

/// True when the rail's rows changed.
pub fn sync(w: &mut Window, _tx: &mut Tx) -> bool {
    if !std::mem::replace(&mut w.areas.rail.started, true) {
        if let Some(open) = w.prefs.value::<BTreeSet<String>>("open_folders")
            && !open.is_empty()
        {
            w.dispatch(Action::OpenFolders(open.into_iter().collect()));
        }
        icebreak_rune_kit::category_folds::WindowCategoryFolds::restore_category_folds(w);
    }
    let revision = w.prefs.revision();
    if w.areas.rail.read_at != Some(revision) {
        w.areas.rail.read_at = Some(revision);
        w.areas.rail.plain = w.prefs.value::<bool>("plain_folder_icons").unwrap_or(false);
    }
    let plain = w.areas.rail.plain;
    let column = w.follow_column();
    // The model is in `areas`, the state in the client: take it out.
    let mut model = std::mem::take(&mut w.areas.rail.model);
    let changed = column | model.follow(w.client.state(), plain, w.plugin_taken_folders());
    w.areas.rail.model = model;
    if changed {
        w.rail_pictures();
    }
    changed
}

pub fn overlays(_w: &Window, _out: &mut Vec<El>) {}
