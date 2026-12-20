//! The colour editor for one of the person's themes made of colours
//! alone, in Themes' Create tab: what it starts from, Dark, and every
//! colour as text. The window shows each change as it's made; Save keeps
//! it and Cancel puts the theme from before back.

use std::path::Path;

use icebreak_core::i18n::{fill, tr};
use icebreak_themes::theme::{self as palette, Custom};
use rune::{El, TextEdit, col, el, row, text, text_input};

use super::super::{
    form,
    picking::{self, Purpose},
};
use crate::{
    look::{Look, colour, type_},
    view::kit::{Kind, small_button},
    window::Window,
};

/// A colour's field: its name as `layout.toml` has it, its text, the text
/// last read, and whether that's a colour.
pub struct Field {
    token: String,
    text: TextEdit,
    seen: String,
    wrong: bool,
}

/// The editor while it's open.
pub struct Editor {
    /// The theme edited, by id; none for a new one.
    editing: Option<String>,
    base: &'static str,
    theme: palette::Theme,
    /// The parts it colours on its own; the rest follow its colours.
    parts: palette::Parts,
    pub name: TextEdit,
    fields: Vec<Field>,
    /// The theme a new one started as, among `palette::starts`.
    start: usize,
    /// Delete was pressed once; the next press deletes.
    confirming: bool,
    /// The window's look before the editor opened, for Cancel.
    before: Look,
}

/// What a theme copied from another is called until it's named.
fn copy_name(name: &str) -> String {
    fill(tr("{} copy"), &[&name])
}

impl Editor {
    fn new(
        editing: Option<String>,
        base: &'static str,
        theme: palette::Theme,
        parts: palette::Parts,
        name: &str,
        before: Look,
    ) -> Self {
        let mut editor = Self {
            editing,
            base,
            theme,
            parts,
            name: TextEdit::new(name),
            fields: Vec::new(),
            start: 0,
            confirming: false,
            before,
        };
        editor.fill();
        editor
    }

    /// Every field's text from the theme's colours.
    fn fill(&mut self) {
        self.fields = palette::Theme::NAMES
            .iter()
            .map(|name| palette::token(name))
            .chain(palette::Parts::TOKENS.iter().map(|&part| part.to_owned()))
            .enumerate()
            .filter_map(|(index, token)| {
                let hex = palette::hex(self.colour(index)?);
                Some(Field {
                    token,
                    text: TextEdit::new(&hex),
                    seen: hex,
                    wrong: false,
                })
            })
            .collect();
    }

    /// Field `index`'s colour as the window shows it: a part not set shows
    /// the colour it follows.
    fn colour(&self, index: usize) -> Option<palette::Colour> {
        match index.checked_sub(palette::Theme::NAMES.len()) {
            None => self.theme.colour(index),
            Some(part) => self.parts.shown(part, &self.theme),
        }
    }

    /// Gives field `index` `colour`; a part takes it as its own. The parts
    /// not set show the colours they follow.
    fn set(&mut self, index: usize, colour: palette::Colour) -> bool {
        if self.colour(index) == Some(colour) {
            return false;
        }
        match index.checked_sub(palette::Theme::NAMES.len()) {
            None => {
                let Some(slot) = self.theme.colour_mut(index) else {
                    return false;
                };
                *slot = colour;
                let first = palette::Theme::NAMES.len();
                for part in 0..palette::Parts::TOKENS.len() {
                    if self.parts.own(part) == Some(None)
                        && let Some(shown) = self.parts.shown(part, &self.theme)
                        && let Some(field) = self.fields.get_mut(first + part)
                    {
                        let hex = palette::hex(shown);
                        field.text.replace_text(&hex);
                        (field.seen, field.wrong) = (hex, false);
                    }
                }
            }
            Some(part) => {
                let Some(slot) = self.parts.own_mut(part) else {
                    return false;
                };
                *slot = Some(colour);
            }
        }
        true
    }

    fn valid(&self) -> bool {
        self.fields.iter().all(|field| !field.wrong)
    }

    /// The name in the field, or "My theme" if it holds none.
    fn kept_name(&self) -> String {
        match self.name.text.trim() {
            "" => tr("My theme").to_owned(),
            name => name.to_owned(),
        }
    }

    /// The theme as a file to share, and the name to suggest for it.
    fn file(&self) -> Option<(String, String)> {
        let name = self.valid().then(|| self.kept_name())?;
        let text = palette::export(&name, self.base, &self.theme, &self.parts);
        Some((palette::file_name(&name), text))
    }
}

/// Opens the editor on a copy of the theme shown, which can start from
/// any other.
pub(super) fn new_theme(w: &mut Window) {
    let shelf = &w.areas.themes.shelf;
    let current = super::chosen_id(w);
    let starts: Vec<_> = palette::starts(&shelf.custom)
        .map(|start| {
            (
                start.id.to_owned(),
                start.base,
                start.theme,
                start.parts,
                copy_name(start.name),
            )
        })
        .collect();
    let at = starts
        .iter()
        .position(|(id, ..)| id == current)
        .unwrap_or(0);
    let (_, base, theme, parts, name) = starts[at].clone();
    let mut editor = Editor::new(None, base, theme, parts, &name, w.look);
    editor.start = at;
    open(w, editor);
}

/// Opens the editor on one of the person's themes.
pub(super) fn edit(w: &mut Window, id: &str) {
    let Some(custom) = w
        .areas
        .themes
        .shelf
        .custom
        .iter()
        .find(|custom| custom.id == id)
    else {
        return;
    };
    let editor = Editor::new(
        Some(custom.id.clone()),
        custom.base,
        custom.theme,
        custom.parts,
        &custom.name,
        w.look,
    );
    open(w, editor);
}

fn open(w: &mut Window, editor: Editor) {
    w.areas.themes.note = None;
    w.areas.themes.tab = super::super::Tab::Create;
    w.look = Look::of(&editor.theme);
    w.areas.themes.editor = Some(editor);
    if w.settings.section != super::super::Section::Themes {
        w.show_section(super::super::Section::Themes);
    }
}

/// Takes what was typed in the colours' fields: the theme takes each that
/// is a colour, and the window shows it. True when something changed.
pub(crate) fn sync(w: &mut Window) -> bool {
    let Some(editor) = w.areas.themes.editor.as_mut() else {
        return false;
    };
    let mut changed = false;
    for index in 0..editor.fields.len() {
        let field = &mut editor.fields[index];
        if field.text.text == field.seen {
            continue;
        }
        field.seen.clone_from(&field.text.text);
        let parsed = palette::parse(&field.seen);
        field.wrong = parsed.is_none();
        changed = true;
        if let Some(colour) = parsed {
            editor.set(index, colour);
        }
    }
    if changed {
        w.look = Look::of(&editor.theme);
    }
    changed
}

/// Closes the editor: the window shows the theme chosen again.
fn close(w: &mut Window) -> Option<Editor> {
    let editor = w.areas.themes.editor.take()?;
    w.look = editor.before;
    Some(editor)
}

pub(super) fn cancel(w: &mut Window) {
    if close(w).is_some() {
        w.areas.themes.note = None;
    }
}

/// Keeps the theme as edited among the person's own, and shows it.
fn save(w: &mut Window) {
    if !w.areas.themes.editor.as_ref().is_some_and(Editor::valid) {
        return;
    }
    let Some(editor) = close(w) else {
        return;
    };
    w.areas.themes.note = None;
    let name = editor.kept_name();
    let custom = &mut w.areas.themes.shelf.custom;
    let saved = editor
        .editing
        .as_ref()
        .and_then(|id| custom.iter_mut().find(|custom| custom.id == *id));
    let id = match saved {
        Some(saved) => {
            saved.name = name;
            saved.theme = editor.theme;
            saved.parts = editor.parts;
            saved.id.clone()
        }
        None => {
            let id = palette::new_id(custom);
            custom.push(Custom {
                id: id.clone(),
                name,
                base: editor.base,
                theme: editor.theme,
                parts: editor.parts,
                creator: None,
                folder: None,
            });
            id
        }
    };
    super::keep_custom(w);
    super::choose(w, &id);
}

/// Deletes the theme edited, at the second press; if it was the chosen
/// one, the one before it shows, else the default.
fn delete(w: &mut Window) {
    let Some(editor) = w.areas.themes.editor.as_mut() else {
        return;
    };
    if !editor.confirming {
        editor.confirming = true;
        return;
    }
    let Some(editor) = close(w) else {
        return;
    };
    w.areas.themes.note = None;
    let Some(id) = editor.editing else {
        return;
    };
    w.areas.themes.shelf.custom.retain(|custom| custom.id != id);
    super::keep_custom(w);
    if w.prefs.theme.as_deref() == Some(id.as_str()) {
        match super::previous(w) {
            Some(previous) => super::choose(w, &previous),
            None => super::turn_off(w),
        }
    }
}

/// Starts a new theme as `at` among the starts, taking its name too unless
/// the person named it.
fn start_from(w: &mut Window, at: usize) {
    let ui = &mut w.areas.themes;
    let starts: Vec<_> = palette::starts(&ui.shelf.custom)
        .map(|start| (start.base, start.theme, start.parts, copy_name(start.name)))
        .collect();
    let (Some(editor), Some((base, theme, parts, name))) = (ui.editor.as_mut(), starts.get(at))
    else {
        return;
    };
    if starts
        .get(editor.start)
        .is_some_and(|before| before.3 == editor.name.text)
    {
        editor.name.replace_text(name);
    }
    (editor.base, editor.theme, editor.parts, editor.start) = (base, *theme, *parts, at);
    editor.fill();
    w.look = Look::of(theme);
}

/// Asks where to save the theme being edited.
fn export(w: &mut Window) {
    let Some((name, _)) = w.areas.themes.editor.as_ref().and_then(Editor::file) else {
        return;
    };
    picking::save(
        w,
        Purpose::ThemeExport,
        tr("Export theme"),
        vec![(tr("Icebreak theme"), &["toml"])],
        name,
    );
}

/// Writes the theme being edited where the dialog said, and says how it
/// went.
pub(super) fn write(w: &mut Window, path: &Path) {
    let Some((_, text)) = w.areas.themes.editor.as_ref().and_then(Editor::file) else {
        return;
    };
    let name = path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    w.areas.themes.note = Some(match std::fs::write(path, text) {
        Ok(()) => (fill(tr("Exported to {}."), &[&name]), false),
        Err(error) => (
            fill(
                tr("Couldn't save the theme file: {}"),
                &[&error.to_string()],
            ),
            true,
        ),
    });
}

fn copy(w: &mut Window, tx: &mut rune::Tx) {
    let Some((_, text)) = w.areas.themes.editor.as_ref().and_then(Editor::file) else {
        return;
    };
    tx.copy(text);
    w.areas.themes.note = Some((tr("Copied the theme to the clipboard.").to_owned(), false));
}

/// The editor: its name, Save and Cancel; what it starts from; Dark; every
/// colour; Copy, Export and Delete.
pub(super) fn view(w: &Window, editor: &Editor) -> El {
    let look = &w.look;
    let valid = editor.valid();
    let name = text_input(&editor.name, type_::ROW)
        .key("settings/theme-editor/name")
        .label(tr("Name"))
        .placeholder(tr("My theme"), look.faint)
        .grow(1.0)
        .padding(8.0)
        .radius(6.0)
        .fill(look.field)
        .color(look.text)
        .on_edit(|w: &mut Window| {
            let ui = &mut w.areas.themes;
            match &mut ui.editor {
                Some(editor) => &mut editor.name,
                None => &mut ui.scratch,
            }
        });
    let mut bar = row().w_full().gap(8.0).items_center().child(name);
    bar = bar.child(small_button(
        look,
        "settings/theme-editor/cancel",
        tr("Cancel"),
        Kind::Plain,
        cancel,
    ));
    let save_button = small_button(
        look,
        "settings/theme-editor/save",
        tr("Save"),
        if valid { Kind::Primary } else { Kind::Plain },
        save,
    );
    bar = bar.child(if valid {
        save_button
    } else {
        save_button.opacity(0.5)
    });
    let mut out = col()
        .key("settings/theme-editor")
        .w_full()
        .gap(14.0)
        .child(bar);
    if editor.editing.is_none() {
        let names: Vec<&str> = palette::starts(&w.areas.themes.shelf.custom)
            .map(|start| start.name)
            .collect();
        out = out.child(form::titled(
            w,
            tr("START FROM"),
            vec![
                form::choice(
                    w,
                    "settings/theme-editor/start",
                    &names,
                    Some(editor.start),
                    start_from,
                )
                .flex_wrap()
                .padding(10.0),
            ],
        ));
    }
    let dark = editor.theme.dark;
    out = out.child(form::line_row(
        w,
        "settings/theme-editor/dark",
        tr("Dark"),
        tr("Drop-down lists and scroll bars draw dark to match."),
        Some(
            form::pill(w, dark)
                .key("settings/theme-editor/dark/switch")
                .role("button")
                .label(tr("Dark"))
                .focusable(true)
                .on_press(|w: &mut Window| {
                    if let Some(editor) = w.areas.themes.editor.as_mut() {
                        editor.theme.dark = !editor.theme.dark;
                        w.look = Look::of(&editor.theme);
                    }
                }),
        ),
    ));
    let mut colours = vec![form::note(
        w,
        tr(
            "Each as #rgb, #rrggbb or #rrggbbaa, or picked from its swatch. The window shows a change as you make it.",
        ),
    )];
    for (index, field) in editor.fields.iter().enumerate() {
        colours.push(colour_row(w, editor, index, field));
    }
    out = out.child(form::titled(w, tr("EVERY COLOUR"), colours));
    let share = |key: &str, label: &str, press: fn(&mut Window)| {
        let button = small_button(look, key, label, Kind::Plain, press);
        if valid { button } else { button.opacity(0.5) }
    };
    let mut actions = row()
        .gap(8.0)
        .child(
            small_button(
                look,
                "settings/theme-editor/copy",
                tr("Copy"),
                Kind::Plain,
                |_| {},
            )
            .on_press(|w: &mut Window, tx: &mut rune::Tx| copy(w, tx))
            .opacity(if valid { 1.0 } else { 0.5 }),
        )
        .child(share("settings/theme-editor/export", tr("Export"), export));
    if editor.editing.is_some() {
        actions = actions.child(small_button(
            look,
            "settings/theme-editor/delete",
            if editor.confirming {
                tr("Delete it for good")
            } else {
                tr("Delete theme")
            },
            Kind::Danger,
            delete,
        ));
    }
    out.child(actions)
}

/// One colour: its swatch, its name and its text, outlined while it isn't
/// a colour.
fn colour_row(w: &Window, editor: &Editor, index: usize, field: &Field) -> El {
    let look = &w.look;
    let shown = editor.colour(index).map_or(look.chat, colour);
    let input = text_input(&field.text, type_::ROW)
        .key(format!("settings/theme-editor/colour/{}", field.token))
        .label(field.token.as_str())
        .placeholder("#rrggbb", look.faint)
        .w(140.0)
        .padding(6.0)
        .radius(6.0)
        .fill(if field.wrong {
            look.danger.alpha(0.16)
        } else {
            look.field
        })
        .color(look.text)
        .on_edit(move |w: &mut Window| {
            let ui = &mut w.areas.themes;
            match ui
                .editor
                .as_mut()
                .and_then(|editor| editor.fields.get_mut(index))
            {
                Some(field) => &mut field.text,
                None => &mut ui.scratch,
            }
        });
    // Its name, with "Not a colour" under it while its text isn't one.
    let mut words = col().grow(1.0).min_w(0.0).child(
        text(field.token.as_str())
            .font(type_::ROW)
            .color(look.text)
            .truncate(),
    );
    if field.wrong {
        words = words.child(
            text(tr("Not a colour"))
                .font(type_::SMALL)
                .color(look.danger),
        );
    }
    row()
        .w_full()
        .px(12.0)
        .py(4.0)
        .gap(10.0)
        .items_center()
        .child(el().size(22.0, 22.0).radius(6.0).fill(shown))
        .child(words)
        .child(input)
}
