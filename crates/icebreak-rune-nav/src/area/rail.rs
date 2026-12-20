//! The server rail: what it lists (`rail.rs`), the folders' opening and a
//! server or folder being dragged to another place.

#[cfg(feature = "plugins")]
use crate::areas::nav::plugins::column::WindowPluginsColumn;
#[cfg(not(feature = "plugins"))]
use icebreak_rune_plugins_ui::look::WindowPluginsLook;
use std::collections::BTreeSet;

use icebreak_core::application::Action;
use rune::{El, Tx};

use icebreak_rune_kit::layer::Layer;
use icebreak_rune_kit::window::Window;

/// The rail has no Escape of its own: Rune cancels a drag by itself.
pub(crate) fn escape(_w: &mut Window, _layer: Layer) -> bool {
    false
}

/// True when the rail's rows changed.
pub(crate) fn sync(w: &mut Window, _tx: &mut Tx) -> bool {
    if !std::mem::replace(&mut w.areas.rail.started, true)
        && let Some(open) = w.prefs.value::<BTreeSet<String>>("open_folders")
        && !open.is_empty()
    {
        // The folders left open at the last start.
        w.dispatch(Action::OpenFolders(open.into_iter().collect()));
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

pub(crate) fn overlays(_w: &Window, _out: &mut Vec<El>) {}
