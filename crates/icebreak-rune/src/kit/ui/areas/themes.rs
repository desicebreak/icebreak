//! State the window keeps between frames for `area/themes`.

use rune::TextEdit;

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
