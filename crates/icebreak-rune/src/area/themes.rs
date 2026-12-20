//! Themes: appearance, the themes page, the marketplace, the creator, fonts and desktop icons.

use rune::{El, Tx};

use super::Layer;
use crate::window::Window;

/// True when this area closed something at `layer`: Escape closes
/// Import's choices.
pub(super) fn escape(w: &mut Window, layer: Layer) -> bool {
    if layer != Layer::Overlay || !w.settings.open {
        return false;
    }
    std::mem::take(&mut w.areas.themes.import_open)
}

/// True when this area changed what the view shows.
pub(super) fn sync(w: &mut Window, tx: &mut Tx) -> bool {
    crate::view::settings::themes_sync(w, tx)
}

/// Pushes this area's overlays over the workspace.
pub(super) fn overlays(_w: &Window, _out: &mut Vec<El>) {}
