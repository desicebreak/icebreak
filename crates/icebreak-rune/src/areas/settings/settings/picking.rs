//! The system's file dialogs for Settings' pages: Game Activity's Browse,
//! Appearance's font files and theme import, the theme editor's export, a
//! desktop icon. A page asks through [`crate::dialogs`]: what is opened
//! comes back as [`Inbound::SettingsFiles`] once each file has a local
//! path; where to save goes straight to the page, which writes to a path.

pub use icebreak_rune_kit::ui::settings::Filters;
pub use icebreak_rune_kit::ui::settings::Purpose;
pub use icebreak_rune_kit::ui::settings::SettingsAsk;
use icebreak_rune_kit::{dialogs::Ask, window::Window};

/// Opens the dialog for `purpose`, titled `title`, with `filters` (a name
/// and extensions each); `many` lets it choose more than one.
pub(super) fn pick(
    w: &mut Window,
    purpose: Purpose,
    title: &'static str,
    filters: Filters,
    many: bool,
) {
    w.ask(Ask::Settings(SettingsAsk {
        purpose,
        title,
        filters,
        many,
        save: None,
        picked: super::picked,
    }));
}

/// Opens the dialog that asks where to save a file for `purpose`,
/// suggesting `file_name`.
pub(super) fn save(
    w: &mut Window,
    purpose: Purpose,
    title: &'static str,
    filters: Filters,
    file_name: String,
) {
    w.ask(Ask::Settings(SettingsAsk {
        purpose,
        title,
        filters,
        many: false,
        save: Some(file_name),
        picked: super::picked,
    }));
}
