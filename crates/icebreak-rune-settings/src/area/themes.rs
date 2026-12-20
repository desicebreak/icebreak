//! Themes: appearance, the themes page, the marketplace, the creator, fonts and desktop icons.

use rune::{El, Tx};

use icebreak_rune_kit::layer::Layer;
use icebreak_rune_kit::window::Window;

/// True when this area closed something at `layer`: Escape closes
/// Import's choices.
pub(crate) fn escape(w: &mut Window, layer: Layer) -> bool {
    if layer != Layer::Overlay || !w.settings.open {
        return false;
    }
    std::mem::take(&mut w.areas.themes.import_open)
}

/// True when this area changed what the view shows.
pub(crate) fn sync(w: &mut Window, tx: &mut Tx) -> bool {
    crate::areas::settings::settings::themes_sync(w, tx)
}

/// Pushes this area's overlays over the workspace.
pub(crate) fn overlays(_w: &Window, _out: &mut Vec<El>) {}
