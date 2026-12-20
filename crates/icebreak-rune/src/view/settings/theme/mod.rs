//! The themes Settings offers and the one the window shows: the built-in
//! ones, the person's own (colours alone, kept in `layout.toml` as
//! `custom_themes`), and installed packages, of which Rune draws the
//! colours. Choosing one keeps it (`theme`, and
//! `previous_theme` for Revert); Turn off theme shows the default.

mod appearance;
mod editor;
mod package_options;
mod page;
mod window_look;

use std::{collections::BTreeMap, path::Path};

use icebreak_core::i18n::{fill, tr, trn};
use icebreak_themes::{
    theme::{self as palette, Custom},
    themes::{
        install::Themes,
        options::{self, Choices},
        package::Mode,
        window,
    },
};

pub(super) use appearance::page as appearance_page;
pub use editor::Editor;
pub use page::Trial;
pub(super) use page::page as themes_page;
pub(super) use window_look::{cards as window_cards, picked_icon};

use crate::{look::Look, prefs::Prefs, window::Window};

/// An installed package as Settings lists it, with the colours it
/// resolves to.
pub struct Packaged {
    pub id: String,
    pub name: String,
    pub description: String,
    pub authors: Vec<String>,
    pub palette: palette::Theme,
    /// What its person can switch, choose or slide in it.
    pub options: Vec<icebreak_themes::themes::options::ThemeOption>,
    /// What it makes of the window behind it, if anything.
    pub window: Option<window::Window>,
}

/// What Settings has read of the themes, kept while it's open.
#[derive(Default)]
pub struct Shelf {
    loaded: bool,
    pub custom: Vec<Custom>,
    pub installed: Vec<Packaged>,
    /// Installed themes that couldn't be opened, and why.
    pub refused: Vec<(String, String)>,
}

/// The person's own themes, as `layout.toml` keeps them.
fn custom_of(prefs: &Prefs) -> Vec<Custom> {
    prefs.get("custom_themes").unwrap_or_default()
}

/// The colours an installed package resolves to, dark where it has both.
pub(crate) fn palette_of(
    package: &icebreak_themes::themes::package::Package,
    choices: &Choices,
) -> Result<(palette::Theme, Option<window::Window>), String> {
    let wanted = match choices.get(options::MODE).and_then(|v| v.as_str()) {
        Some("light") => Mode::Light,
        _ => Mode::Dark,
    };
    let resolved = package
        .resolve_with(package.mode_for(wanted), choices)
        .map_err(|error| error.to_string())?;
    let mut colours = palette::find(&resolved.base).map_or(palette::YAP, |base| base.theme);
    colours.dark = resolved.dark;
    for (token, paint) in &resolved.colours {
        if let Some(slot) = palette::token_index(token).and_then(|index| colours.colour_mut(index))
        {
            *slot = palette::Colour::from_argb(paint.solid());
        }
    }
    Ok((colours, resolved.window))
}

/// Every installed package that opens, and those that don't, with why.
fn installed(prefs: &Prefs, root: &Path) -> (Vec<Packaged>, Vec<(String, String)>) {
    let choices: BTreeMap<String, Choices> = prefs.get("theme_options").unwrap_or_default();
    let (found, mut refused) = Themes::open(root).installed_and_refused();
    let mut shown = Vec::with_capacity(found.len());
    for theme in found {
        let none = Choices::default();
        let chosen = choices.get(&theme.id).unwrap_or(&none);
        match palette_of(&theme.package, chosen) {
            Ok((palette, window)) => shown.push(Packaged {
                name: theme.package.name.clone(),
                description: theme.package.description.clone(),
                authors: theme.package.authors.clone(),
                options: theme.package.options.clone(),
                id: theme.id,
                palette,
                window,
            }),
            Err(error) => refused.push((theme.id, error)),
        }
    }
    (shown, refused)
}

/// The colours theme `id` shows, from the built-in, the person's own or an
/// installed package; none for one that's gone.
fn colours(id: &str, custom: &[Custom], packaged: &[Packaged]) -> Option<palette::Theme> {
    if let Some((_, theme, _)) = palette::lookup(id, custom) {
        return Some(theme);
    }
    packaged
        .iter()
        .find(|package| package.id == id)
        .map(|package| package.palette)
}

/// The window's look as it starts: the theme `layout.toml` chose, read
/// from disk only when it's an installed package.
pub(crate) fn look(prefs: &Prefs, root: &Path) -> Look {
    let Some(id) = prefs.theme.as_deref() else {
        return Look::from_id(None).1;
    };
    let custom = custom_of(prefs);
    if let Some((_, theme, _)) = palette::lookup(id, &custom) {
        return Look::of(&theme);
    }
    let (packaged, _) = installed(prefs, root);
    colours(id, &custom, &packaged).map_or_else(|| Look::from_id(None).1, |theme| Look::of(&theme))
}

impl Shelf {
    /// Reads the themes again, as Settings opens Appearance or Themes.
    pub(crate) fn load(w: &mut Window) {
        let custom = custom_of(&w.prefs);
        let (installed, refused) = installed(&w.prefs, w.client.root());
        let shelf = &mut w.areas.themes.shelf;
        shelf.custom = custom;
        shelf.installed = installed;
        shelf.refused = refused;
        shelf.loaded = true;
    }

    /// The name theme `id` goes by.
    pub fn name<'a>(&'a self, id: &'a str) -> Option<&'a str> {
        if let Some(built_in) = palette::find(id) {
            return Some(built_in.name);
        }
        self.custom
            .iter()
            .find(|custom| custom.id == id)
            .map(|custom| custom.name.as_str())
            .or_else(|| {
                self.installed
                    .iter()
                    .find(|package| package.id == id)
                    .map(|package| package.name.as_str())
            })
    }
}

/// The theme shown, by id: the default while none is chosen.
pub(super) fn chosen_id(w: &Window) -> &str {
    w.prefs.theme.as_deref().unwrap_or(palette::YAP_BUILT_IN.id)
}

/// The theme Revert goes back to, while it's another and still here.
pub(super) fn previous(w: &Window) -> Option<String> {
    let previous: String = w.prefs.get("previous_theme")?;
    let shelf = &w.areas.themes.shelf;
    (w.prefs.theme.as_deref() != Some(previous.as_str()) && shelf.name(&previous).is_some())
        .then_some(previous)
}

/// Shows theme `id` and keeps it chosen; what it replaced is what Revert
/// goes back to.
pub(super) fn choose(w: &mut Window, id: &str) {
    let shelf = &w.areas.themes.shelf;
    let Some(theme) = colours(id, &shelf.custom, &shelf.installed) else {
        return;
    };
    if w.prefs.theme.as_deref() != Some(id) {
        let before = w.prefs.theme.clone();
        w.prefs.put("previous_theme", &before);
    }
    w.prefs.set_theme(id);
    w.look = Look::of(&theme);
}

/// Shows the default theme, keeping none chosen: it stays off at the next
/// start, and the theme that showed is the one Revert returns to.
pub(crate) fn turn_off(w: &mut Window) {
    if let Some(shown) = w.prefs.theme.take() {
        w.prefs.put("previous_theme", &shown);
    }
    w.prefs.unset("theme");
    w.look = Look::from_id(None).1;
}

pub(super) fn revert(w: &mut Window) {
    if let Some(previous) = previous(w) {
        choose(w, &previous);
    }
}

/// Keeps the person's themes in `layout.toml`.
fn keep_custom(w: &mut Window) {
    let custom = std::mem::take(&mut w.areas.themes.shelf.custom);
    w.prefs.put("custom_themes", &custom);
    w.areas.themes.shelf.custom = custom;
}

/// Keeps the theme in a theme file's bytes among the person's own and
/// shows it, or says why it can't.
pub(super) fn keep_file(w: &mut Window, bytes: &[u8]) {
    if editing(w) {
        return;
    }
    let imported = match palette::import(bytes) {
        Ok(imported) => imported,
        Err(error) => {
            w.areas.themes.note = Some((error.to_string(), true));
            return;
        }
    };
    let custom = &mut w.areas.themes.shelf.custom;
    let id = palette::new_id(custom);
    custom.push(Custom {
        id: id.clone(),
        name: imported.name.clone(),
        base: imported.base,
        theme: imported.theme,
        parts: imported.parts,
        creator: None,
        folder: None,
    });
    keep_custom(w);
    choose(w, &id);
    let skipped = match imported.skipped {
        0 => String::new(),
        skipped => trn(
            " {n} colour in the file isn't a colour, so it uses the base theme's.",
            " {n} colours in the file aren't colours, so it uses the base theme's.",
            skipped,
        ),
    };
    let note = fill(tr("Imported {}."), &[&imported.name]) + skipped.as_str();
    w.areas.themes.note = Some((note, false));
}

/// Reads a theme file and keeps it, or says why it can't.
pub(super) fn import_file(w: &mut Window, path: &Path) {
    use std::io::Read;
    if editing(w) {
        return;
    }
    let mut bytes = Vec::new();
    let read = std::fs::File::open(path)
        .and_then(|file| file.take(palette::FILE_LIMIT + 1).read_to_end(&mut bytes));
    match read {
        Ok(_) => keep_file(w, &bytes),
        Err(error) => {
            w.areas.themes.note = Some((
                fill(tr("Couldn't read the file: {}"), &[&error.to_string()]),
                true,
            ));
        }
    }
}

/// Whether a theme is being edited, saying so: nothing is imported
/// meanwhile, as the colours the window shows are the edit's.
fn editing(w: &mut Window) -> bool {
    let editing = w.areas.themes.editor.is_some();
    if editing {
        w.areas.themes.note = Some((
            tr("Save or cancel the theme being edited first.").to_owned(),
            true,
        ));
    }
    editing
}

/// The clipboard's text as a theme file.
pub(super) fn paste(tx: &mut rune::Tx) {
    tx.read_clipboard(|w: &mut Window, content, _tx| {
        let text = content.text();
        if text.trim().is_empty() {
            if !editing(w) {
                w.areas.themes.note = Some((tr("The clipboard holds no text.").to_owned(), true));
            }
            return;
        }
        keep_file(w, text.as_bytes());
    });
}

/// Settings opened Appearance or Themes: the themes are read again.
pub(crate) fn opened(w: &mut Window) {
    if !w.areas.themes.shelf.loaded || w.areas.themes.editor.is_none() {
        Shelf::load(w);
    }
}

/// What the file dialogs gave the theme pages.
pub(super) fn picked(
    w: &mut Window,
    purpose: super::picking::Purpose,
    paths: &[std::path::PathBuf],
) {
    use super::picking::Purpose;
    match purpose {
        Purpose::ThemeImport => {
            if let Some(path) = paths.first() {
                import_file(w, path);
            }
        }
        Purpose::ThemeExport => {
            if let Some(path) = paths.first() {
                editor::write(w, path);
            }
        }
        Purpose::Fonts => appearance::add_fonts(w, paths),
        _ => {}
    }
}

/// The theme pages' work each frame: the editor's colours as typed, and a
/// theme on trial counting down.
pub(super) fn sync(w: &mut Window, tx: &mut rune::Tx) -> bool {
    let edited = editor::sync(w);
    page::sync(w, tx) || edited
}
