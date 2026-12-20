//! Game Activity: sharing the game played, the games added by hand, and the
//! programs never shown as a game. Both lists are `layout.toml`'s, and
//! detection takes them at once.

use std::path::Path;

use icebreak_core::{application::Action, i18n::tr};
use rune::{El, TextEdit, col, row, text, text_input};
use serde::{Deserialize, Serialize};

use super::{
    catalog::{Card, Key},
    form,
    picking::{Purpose, pick},
    voice::linked,
};
use crate::{
    look::type_,
    view::kit::{Kind, small_button},
    window::Window,
};

/// A custom game's name, at its longest.
const GAME_NAME: usize = 128;

/// A program never shown as a game: on, hidden; off, allowed again.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BlockedGame {
    pub name: String,
    #[serde(default = "on")]
    pub on: bool,
}

fn on() -> bool {
    true
}

/// What the page's fields hold.
#[derive(Default)]
pub struct GamesUi {
    pub executable: TextEdit,
    pub name: TextEdit,
    /// The custom game being edited, by its place.
    pub editing: Option<usize>,
    pub invalid: bool,
    pub blocked: TextEdit,
    pub blocked_invalid: bool,
    /// The games detection found, while their list is open.
    pub detected: Option<Vec<String>>,
}

fn games(w: &Window) -> Vec<(String, String)> {
    games_of(&w.prefs)
}

fn games_of(prefs: &crate::prefs::Prefs) -> Vec<(String, String)> {
    prefs.get("game_executables").unwrap_or_default()
}

fn blocked(w: &Window) -> Vec<BlockedGame> {
    blocked_of(&w.prefs)
}

fn blocked_of(prefs: &crate::prefs::Prefs) -> Vec<BlockedGame> {
    prefs.get("blocked_games").unwrap_or_default()
}

/// Hands both lists to detection, as the window opens.
pub fn apply(prefs: &crate::prefs::Prefs) {
    icebreak_core::discord::set_custom_games(&games_of(prefs));
    apply_blocked(&blocked_of(prefs));
}

fn apply_blocked(list: &[BlockedGame]) {
    let on: Vec<String> = list
        .iter()
        .filter(|g| g.on)
        .map(|g| g.name.clone())
        .collect();
    icebreak_core::discord::set_blocked_games(&on);
}

fn keep_games(w: &mut Window, list: &[(String, String)]) {
    w.prefs.put("game_executables", &list);
    icebreak_core::discord::set_custom_games(list);
}

fn keep_blocked(w: &mut Window, list: &[BlockedGame]) {
    w.prefs.put("blocked_games", &list);
    apply_blocked(list);
}

/// Saves a game: both parts needed, without line breaks, the name at most
/// 128 characters; another entry for the same executable gives way to this
/// one. False when it can't be saved.
pub fn save_game(
    games: &mut Vec<(String, String)>,
    editing: Option<usize>,
    executable: &str,
    name: &str,
) -> bool {
    let (executable, name) = (executable.trim(), name.trim());
    if executable.is_empty()
        || name.is_empty()
        || executable.len() > 4096
        || name.chars().count() > GAME_NAME
        || executable.chars().any(char::is_control)
        || name.chars().any(char::is_control)
    {
        return false;
    }
    let editing = editing.filter(|&index| index < games.len());
    let same = games
        .iter()
        .position(|(other, _)| other == executable)
        .filter(|&same| Some(same) != editing);
    let entry = (executable.to_owned(), name.to_owned());
    match (editing, same) {
        (Some(index), same) => {
            games[index] = entry;
            if let Some(same) = same {
                games.remove(same);
            }
        }
        (None, Some(same)) => games[same] = entry,
        (None, None) => games.push(entry),
    }
    true
}

/// Adds a program never shown as the game played; one listed already is
/// turned on again. False when it can't be kept.
pub fn add_blocked(list: &mut Vec<BlockedGame>, entry: &str) -> bool {
    let entry = entry.trim();
    if entry.is_empty() || entry.len() > 4096 || entry.chars().any(char::is_control) {
        return false;
    }
    match list
        .iter_mut()
        .find(|other| other.name.eq_ignore_ascii_case(entry))
    {
        Some(listed) => listed.on = true,
        None => list.push(BlockedGame {
            name: entry.to_owned(),
            on: true,
        }),
    }
    true
}

/// The executable kept for a chosen file: its whole path, or under Wine
/// only a Windows program's file name.
fn picked_executable(path: &Path) -> Option<String> {
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let exe = path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"));
    let kept = if exe && !cfg!(windows) {
        path.file_name()?.to_str()?.to_owned()
    } else {
        path.to_str()?.to_owned()
    };
    (!kept.chars().any(char::is_control)).then_some(kept)
}

/// The text after Playing a chosen file suggests: its name without the
/// extension.
fn suggested_name(executable: &str) -> String {
    let file = executable.rsplit(['/', '\\']).next().unwrap_or(executable);
    let stem = match file.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => file,
    };
    stem.chars().take(GAME_NAME).collect()
}

/// A file Browse chose.
pub(super) fn picked(w: &mut Window, purpose: Purpose, path: &Path) {
    let Some(executable) = picked_executable(path) else {
        return;
    };
    let ui = &mut w.areas.settings.games;
    if purpose == Purpose::Game {
        if ui.name.text.trim().is_empty() {
            ui.name.replace_text(suggested_name(&executable));
        }
        ui.executable.replace_text(&executable);
        ui.invalid = false;
    } else {
        ui.blocked.replace_text(&executable);
        ui.blocked_invalid = false;
    }
}

const PROGRAMS: &[(&str, &[&str])] = if cfg!(windows) {
    &[("Programs", &["exe"]), ("All files", &["*"])]
} else {
    &[]
};

fn clear_game(w: &mut Window) {
    let ui = &mut w.areas.settings.games;
    ui.executable.replace_text("");
    ui.name.replace_text("");
    ui.editing = None;
    ui.invalid = false;
}

fn field(w: &Window, id: &str, hint: &str, edit: fn(&mut Window) -> &mut TextEdit) -> El {
    let look = &w.look;
    let shown = edit_ref(w, id);
    text_input(shown, type_::ROW)
        .key(id)
        .label(hint)
        .placeholder(hint, look.faint)
        .grow(1.0)
        .padding(8.0)
        .radius(6.0)
        .fill(look.field)
        .color(look.text)
        .on_edit(edit)
}

fn edit_ref<'a>(w: &'a Window, id: &str) -> &'a TextEdit {
    let ui = &w.areas.settings.games;
    match id {
        "settings/game/executable" => &ui.executable,
        "settings/game/name" => &ui.name,
        _ => &ui.blocked,
    }
}

pub(super) fn page(w: &Window) -> El {
    let state = w.client.state();
    let linked = linked(w);
    let shown = state.discord_show_game;
    let mut share = vec![if linked {
        form::switch(w, "settings/share-game", Key::ShareGame, shown, move |w| {
            w.dispatch(Action::ShowGame(!shown));
        })
    } else {
        form::setting(
            w,
            "settings/share-game",
            Key::ShareGame,
            Some(form::pill(w, shown)),
        )
    }];
    if !linked {
        share.push(form::note(w, tr("Link a Discord account first.")));
    }
    col()
        .w_full()
        .gap(16.0)
        .child(form::card(w, Card::Games, share))
        .child(form::titled(w, tr("Custom games"), custom(w)))
        .child(form::titled(
            w,
            tr("Never show as a game"),
            never(w, linked && shown),
        ))
}

fn custom(w: &Window) -> Vec<El> {
    let look = &w.look;
    let ui = &w.areas.settings.games;
    let mut rows = vec![form::note(
        w,
        tr(
            "Name a game by its executable, a file name or a full path (Browse finds one), and what to show after Playing. These come before the games Icebreak knows, but a game's Rich Presence comes first.",
        ),
    )];
    for (index, (executable, name)) in games(w).into_iter().enumerate() {
        let end = row()
            .gap(6.0)
            .child(small_button(
                look,
                format!("settings/game/{index}/edit"),
                tr("Edit"),
                Kind::Plain,
                move |w| {
                    let Some((executable, name)) = games(w).get(index).cloned() else {
                        return;
                    };
                    let ui = &mut w.areas.settings.games;
                    ui.executable.replace_text(&executable);
                    ui.name.replace_text(&name);
                    ui.editing = Some(index);
                    ui.invalid = false;
                },
            ))
            .child(small_button(
                look,
                format!("settings/game/{index}/remove"),
                tr("Remove"),
                Kind::Plain,
                move |w| {
                    clear_game(w);
                    let mut list = games(w);
                    if index < list.len() {
                        list.remove(index);
                        keep_games(w, &list);
                    }
                },
            ));
        rows.push(form::line_row(
            w,
            &format!("settings/game/{index}"),
            &name,
            &executable,
            Some(end),
        ));
    }
    rows.push(
        row()
            .w_full()
            .gap(8.0)
            .px(12.0)
            .items_center()
            .child(field(
                w,
                "settings/game/executable",
                tr("Executable name or full path"),
                |w| &mut w.areas.settings.games.executable,
            ))
            .child(small_button(
                look,
                "settings/game/browse",
                tr("Browse"),
                Kind::Plain,
                |w| {
                    pick(w, Purpose::Game, "Choose a game", PROGRAMS.to_vec(), false);
                },
            )),
    );
    rows.push(row().w_full().px(12.0).child(field(
        w,
        "settings/game/name",
        tr("Text after Playing (up to 128 characters)"),
        |w| &mut w.areas.settings.games.name,
    )));
    if ui.invalid {
        rows.push(form::warning(
            w,
            tr("Enter an executable and a name of up to 128 characters, without line breaks."),
        ));
    }
    let editing = ui.editing.is_some();
    let mut buttons = row().gap(6.0).px(12.0).py(6.0).child(small_button(
        look,
        "settings/game/save",
        if editing {
            tr("Save game")
        } else {
            tr("Add game")
        },
        Kind::Primary,
        |w| {
            let ui = &w.areas.settings.games;
            let (editing, executable, name) =
                (ui.editing, ui.executable.text.clone(), ui.name.text.clone());
            let mut list = games(w);
            if save_game(&mut list, editing, &executable, &name) {
                clear_game(w);
                keep_games(w, &list);
            } else {
                w.areas.settings.games.invalid = true;
            }
        },
    ));
    if editing {
        buttons = buttons.child(small_button(
            look,
            "settings/game/cancel",
            tr("Cancel"),
            Kind::Plain,
            clear_game,
        ));
    }
    rows.push(buttons);
    rows
}

fn never(w: &Window, scanning: bool) -> Vec<El> {
    let look = &w.look;
    let ui = &w.areas.settings.games;
    let mut rows = vec![form::note(
        w,
        tr(
            "Some programs Icebreak takes for games aren't. Name one by its executable, a file name or a full path (Browse finds one), or by the name shown after Playing, and it isn't shown as the game you play.",
        ),
    )];
    for (index, entry) in blocked(w).into_iter().enumerate() {
        let end = row()
            .gap(6.0)
            .items_center()
            .child(
                form::pill(w, entry.on)
                    .key(format!("settings/never/{index}/on"))
                    .role("button")
                    .label(entry.name.as_str())
                    .focusable(true)
                    .on_press(move |w: &mut Window| {
                        let mut list = blocked(w);
                        if let Some(game) = list.get_mut(index) {
                            game.on = !game.on;
                            keep_blocked(w, &list);
                        }
                    }),
            )
            .child(small_button(
                look,
                format!("settings/never/{index}/remove"),
                tr("Remove"),
                Kind::Plain,
                move |w| {
                    let mut list = blocked(w);
                    if index < list.len() {
                        list.remove(index);
                        keep_blocked(w, &list);
                    }
                },
            ));
        let hint = if entry.on {
            "Hidden: never shown as a game"
        } else {
            "Allowed: shown as a game while it runs"
        };
        rows.push(form::line_row(
            w,
            &format!("settings/never/{index}"),
            &entry.name,
            hint,
            Some(end),
        ));
    }
    rows.push(
        row()
            .w_full()
            .gap(8.0)
            .px(12.0)
            .items_center()
            .child(field(
                w,
                "settings/never/entry",
                tr("Executable, full path or name shown after Playing"),
                |w| &mut w.areas.settings.games.blocked,
            ))
            .child(small_button(
                look,
                "settings/never/browse",
                tr("Browse"),
                Kind::Plain,
                |w| {
                    pick(
                        w,
                        Purpose::NeverGame,
                        "Choose a program never shown as a game",
                        PROGRAMS.to_vec(),
                        false,
                    );
                },
            )),
    );
    if ui.blocked_invalid {
        rows.push(form::warning(
            w,
            tr("Enter an executable or a name, without line breaks."),
        ));
    }
    let mut buttons = row().gap(6.0).px(12.0).py(6.0);
    if scanning {
        buttons = buttons.child(small_button(
            look,
            "settings/never/detected",
            tr("Choose from detected games"),
            Kind::Plain,
            |w| {
                let ui = &mut w.areas.settings.games;
                ui.detected = match ui.detected.take() {
                    Some(_) => None,
                    None => Some(icebreak_core::discord::detected_games()),
                };
            },
        ));
    }
    buttons = buttons.child(small_button(
        look,
        "settings/never/add",
        tr("Never show"),
        Kind::Plain,
        |w| {
            let entry = w.areas.settings.games.blocked.text.clone();
            let mut list = blocked(w);
            if add_blocked(&mut list, &entry) {
                w.areas.settings.games.blocked.replace_text("");
                w.areas.settings.games.blocked_invalid = false;
                keep_blocked(w, &list);
            } else {
                w.areas.settings.games.blocked_invalid = true;
            }
        },
    ));
    rows.push(buttons);
    if let Some(detected) = ui.detected.as_ref().filter(|_| scanning) {
        let mut list = col().w_full().gap(2.0).px(12.0);
        if detected.is_empty() {
            list = list.child(
                text(tr("No game detected right now"))
                    .font(type_::SMALL)
                    .color(look.muted),
            );
        }
        for (at, name) in detected.iter().enumerate() {
            let name = name.clone();
            list = list.child(small_button(
                look,
                format!("settings/never/detected/{at}"),
                name.clone(),
                Kind::Plain,
                move |w| {
                    let mut list = blocked(w);
                    if add_blocked(&mut list, &name) {
                        keep_blocked(w, &list);
                    }
                    w.areas.settings.games.detected = None;
                },
            ));
        }
        rows.push(list);
    }
    if !scanning {
        rows.push(form::note(
            w,
            "Choose from detected games lists the programs Icebreak takes for games while Share the game you play is on.",
        ));
    }
    rows
}
