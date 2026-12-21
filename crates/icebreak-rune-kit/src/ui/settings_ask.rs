//! What a Settings page asks a file dialog for, and who takes the files.

use crate::window::Window;

/// What a page asked a file for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    /// Game Activity: a game's executable.
    Game,
    /// Game Activity: a program never shown as a game.
    NeverGame,
    /// Appearance: a theme file to import.
    ThemeImport,
    /// Themes' editor: where to save the theme as a file.
    ThemeExport,
    /// Appearance: font files to draw the window in.
    Fonts,
    /// Window: a picture for the app's icon, or the tray's when false.
    Icon(bool),
}

/// A name and the extensions it takes, for a dialog's filter.
pub type Filters = Vec<(&'static str, &'static [&'static str])>;

/// A dialog a Settings page asked for.
pub struct SettingsAsk {
    /// Takes the files chosen, once each has a path: Settings' own.
    pub picked: fn(&mut Window, Purpose, &[std::path::PathBuf]),
    pub purpose: Purpose,
    pub title: &'static str,
    pub filters: Filters,
    /// Open more than one file.
    pub many: bool,
    /// Ask where to save, suggesting this name.
    pub save: Option<String>,
}
