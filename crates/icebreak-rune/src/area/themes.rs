//! Themes: appearance, the themes page, the marketplace, the creator, fonts and desktop icons.

use rune::{El, TextEdit, Tx};

use super::Layer;
use crate::window::Window;

/// What this area keeps between frames.
#[derive(Default)]
pub struct Ui {
    /// The tab Themes shows.
    pub tab: crate::view::settings::Tab,
    /// The themes Settings read: the person's own and those installed.
    pub shelf: crate::view::settings::Shelf,
    /// The colour editor, while a theme is edited.
    pub editor: Option<crate::view::settings::Editor>,
    /// An installed theme shown for a while, and the seconds last shown.
    pub trial: Option<crate::view::settings::Trial>,
    pub trial_shown: Option<u64>,
    /// How the last import, export or copy went, and whether it failed.
    pub note: Option<(String, bool)>,
    /// Appearance's filter: all, dark or light themes.
    pub filter: usize,
    /// Whether Appearance's Import offers its two ways.
    pub import_open: bool,
    /// Why the last icon chosen couldn't be used.
    pub icon_error: Option<String>,
    /// Where an edit lands when the field it was for is gone.
    pub scratch: TextEdit,
}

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
