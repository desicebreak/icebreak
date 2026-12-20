//! The system's file dialogs for Settings' pages: Game Activity's Browse,
//! Appearance's font files and theme import, the theme editor's export, a
//! desktop icon. A page asks through [`crate::dialogs`]: what is opened
//! comes back as [`Inbound::SettingsFiles`] once each file has a local
//! path; where to save goes straight to the page, which writes to a path.

use std::path::PathBuf;

use rune::Tx;

use crate::{
    dialogs::{Ask, options},
    pump::Inbound,
    window::Window,
};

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
pub(crate) type Filters = Vec<(&'static str, &'static [&'static str])>;

/// A dialog a Settings page asked for.
pub(crate) struct SettingsAsk {
    purpose: Purpose,
    title: &'static str,
    filters: Filters,
    /// Open more than one file.
    many: bool,
    /// Ask where to save, suggesting this name.
    save: Option<String>,
}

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
    }));
}

/// Shows the dialog asked for, with the `Tx` the window's `poll` has.
pub(crate) fn show(ask: SettingsAsk, tx: &mut Tx) {
    let SettingsAsk {
        purpose,
        title,
        filters,
        many,
        save,
    } = ask;
    let mut options = options(title);
    for (name, extensions) in filters {
        options = options.filter(name, extensions);
    }
    let found = move |paths: Vec<PathBuf>| Inbound::SettingsFiles(purpose, paths);
    if let Some(name) = save {
        options.file_name = Some(name);
        tx.pick_save_file(options, move |w: &mut Window, result, _| {
            w.answered();
            match result {
                Ok(Some(handle)) => match handle.path() {
                    Some(path) => super::picked(w, purpose, &[path.to_owned()]),
                    None => {
                        tracing::warn!(name = handle.name(), "saving needs a place with a path");
                    }
                },
                Ok(None) => {}
                Err(error) => tracing::warn!(%error, "could not show the save dialog"),
            }
        });
    } else if many {
        tx.pick_files(options, move |w: &mut Window, result, _| {
            w.picked_many(result, found);
        });
    } else {
        tx.pick_file(options, move |w: &mut Window, result, _| {
            w.picked_one(result, move |path| found(vec![path]));
        });
    }
}
