//! Settings: the catalog, search and reset, and the pages without a theme.
//! What Settings keeps between frames lives here; the pages that use it
//! are under `view/settings/`.

use rune::{El, Tx};

use super::Layer;
use crate::window::Window;

/// True when this area closed something at `layer`.
pub(super) fn escape(w: &mut Window, layer: Layer) -> bool {
    if layer != Layer::Overlay || !w.settings.open {
        return false;
    }
    let ui = &mut w.areas.settings;
    if !ui.query.text.is_empty() {
        ui.query.replace_text("");
        return true;
    }
    ui.more.take().is_some()
}

/// True when this area changed what the view shows.
pub(super) fn sync(w: &mut Window, tx: &mut Tx) -> bool {
    crate::view::settings::sync(w, tx)
}

/// Pushes this area's overlays over the workspace.
pub(super) fn overlays(_w: &Window, _out: &mut Vec<El>) {}
