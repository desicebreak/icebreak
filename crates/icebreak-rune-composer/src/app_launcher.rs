//! The apps launcher over the composer's right end: each app of the open
//! room with its slash commands, and a search of them. Choosing one has the
//! composer write it, as picking it after `/` does.

use std::sync::Arc;

use icebreak_app_account::prelude::*;
use icebreak_app_state::{Action, OverlayAction, SlashCommand};
use icebreak_text::i18n::{self, tr};
use rune::{Align, El, ScrollSpec, TextEdit, Tx, col, row, text, text_input};

use crate::picker::{self, WindowPicker};
use icebreak_rune_kit::{
    icons,
    look::type_,
    widgets::{Kind, centered, initials, small_button},
    window::Window,
};

const APP_H: f32 = 40.0;
const COMMAND_H: f32 = 48.0;

/// A line of the list: an app, or one of its commands under it.
enum Line {
    App { name: String, icon: Option<String> },
    Command(SlashCommand),
}

/// The composer's Apps button: opens the launcher, or closes it.
pub fn press(w: &mut Window) {
    if w.composer_tools.apps_open {
        close(w);
        return;
    }
    w.close_picker();
    w.composer_tools.tools_open = false;
    w.composer_tools.apps_open = true;
    w.composer_tools.apps_query = TextEdit::new("");
    w.dispatch(Action::Overlay(OverlayAction::AskAppCommands));
}

pub fn close(w: &mut Window) {
    w.composer_tools.apps_open = false;
    w.composer_tools.apps_query = TextEdit::new("");
}

pub fn view(w: &Window) -> El {
    let look = &w.look;
    let search = picker::search(
        w,
        text_input(&w.composer_tools.apps_query, type_::ROW)
            .key("composer/apps-search")
            .label(tr("Search for commands"))
            .placeholder(tr("Search for commands"), look.faint)
            .align_y(Align::Center)
            .color(look.text)
            .on_edit(|w: &mut Window| &mut w.composer_tools.apps_query)
            .on_submit(|w: &mut Window, tx: &mut Tx| {
                if let Some(first) = offered(w).into_iter().next() {
                    choose(w, first.command, first.path, tx);
                }
            }),
    );
    let room = w.mobile.layout().width;
    let width = if w.compact() {
        room
    } else {
        picker::MODAL_W.min((room - 16.0).max(0.0))
    };
    let height = picker::panel_height(w, picker::MODAL_H);
    let card = col()
        .key("composer/apps-panel")
        .modal(true, close)
        .w(width)
        .h(height)
        .border(1.0, look.line)
        .radius(12.0)
        .fill(look.raised)
        .child(
            row()
                .w_full()
                .px(12.0)
                .pt(12.0)
                .pb(8.0)
                .gap(8.0)
                .items_center()
                .child(search)
                // A finger has no Escape, and an iPhone no Back.
                .children(w.fingers().then(|| {
                    let button = icons::icon_button(
                        look,
                        "composer/apps-close",
                        &icons::X,
                        tr("Close"),
                        Kind::Plain,
                        close,
                    );
                    w.tapped(button)
                })),
        )
        .children(notice(w))
        .child(body(w));
    let anchor = w.picker.composer_bounds.filter(|_| !w.compact());
    picker::over_composer(w, "composer/apps-backdrop", card, anchor, width, height)
}

/// The open room's commands the search finds.
fn offered(w: &Window) -> Vec<SlashCommand> {
    let Some(room) = w.client.state().selected.as_deref() else {
        return Vec::new();
    };
    let query = &w.composer_tools.apps_query.text;
    w.client.app.slash_commands(room, query)
}

/// What choosing a command does to what the composer holds.
fn notice(w: &Window) -> Option<El> {
    let state = w.client.state();
    let words = if let Some(draft) = state.command_draft() {
        draft
            .options
            .iter()
            .any(|option| !option.shown().is_empty())
            .then(|| {
                i18n::fill(
                    tr("Choosing another command drops what you've written for /{}."),
                    &[&draft.name],
                )
            })?
    } else if state.slash_query().is_none() && !w.composer.text.trim().is_empty() {
        tr("Your message comes back once the command is sent or cancelled.").to_owned()
    } else {
        return None;
    };
    Some(
        row()
            .key("composer/apps-notice")
            .w_full()
            .px(16.0)
            .pb(8.0)
            .child(
                text(words)
                    .font(type_::SMALL)
                    .color(w.look.secondary)
                    .wrap(),
            ),
    )
}

/// Words in place of the list, and a button under them where there is one.
fn words(w: &Window, key: &str, words: &str, button: Option<El>) -> El {
    col()
        .key(key)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(24.0)
        .gap(12.0)
        .center()
        .child(centered(words, type_::ROW, w.look.muted))
        .children(button)
}

fn ask(w: &mut Window) {
    w.dispatch(Action::Overlay(OverlayAction::AskAppCommands));
}

/// The list, or why there is none yet.
fn body(w: &Window) -> El {
    let state = w.client.state();
    let room = state.selected.as_deref().unwrap_or_default();
    let commands = &state.app_commands;
    if commands.index(room).is_none() {
        if let Some(error) = &commands.error
            && !commands.loading(room)
        {
            let retry = small_button(
                &w.look,
                "composer/apps-retry",
                tr("Try again"),
                Kind::Plain,
                ask,
            );
            return words(w, "composer/apps-error", error, Some(retry));
        }
        if !state.discord().online {
            return words(
                w,
                "composer/apps-offline",
                tr("Discord is disconnected. Icebreak is reconnecting."),
                None,
            );
        }
        let waiting = words(w, "composer/apps-loading", tr("Loading commands…"), None);
        // An index that went out of date with the launcher open is asked
        // for again.
        return if commands.loading(room) {
            waiting
        } else {
            waiting.on_visible(|w: &mut Window, shown, _| {
                if shown {
                    ask(w);
                }
            })
        };
    }
    let lines = lines(offered(w));
    if lines.is_empty() {
        let none = if w.composer_tools.apps_query.text.trim().is_empty() {
            tr("No apps here have commands you can use.")
        } else {
            tr("No commands match")
        };
        return words(w, "composer/apps-empty", none, None);
    }
    let lines = Arc::new(lines);
    let keys = lines.clone();
    let rows = col()
        .key("composer/apps-rows")
        .w_full()
        .growth(rune::GrowthSpec::default())
        .virtual_rows(
            lines.len(),
            COMMAND_H,
            move |_: &Window, index| match &keys[index] {
                Line::App { name, .. } => format!("composer/apps/app/{index}/{name}").into(),
                Line::Command(command) => command_key(command).into(),
            },
            move |w: &Window, index| {
                let line = match &lines[index] {
                    Line::App { name, icon } => app_row(w, name, icon.as_deref()),
                    Line::Command(command) => command_row(w, command),
                };
                // The list keys its rows itself, so each sits in one.
                row().w_full().child(line)
            },
        );
    col()
        .key("composer/apps-list")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(8.0)
        .pb(8.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(rows)
}

/// The commands under their apps, the apps in the order their first
/// commands come.
fn lines(commands: Vec<SlashCommand>) -> Vec<Line> {
    let mut apps: Vec<Vec<SlashCommand>> = Vec::new();
    for command in commands {
        match apps.iter_mut().find(|app| app[0].app == command.app) {
            Some(app) => app.push(command),
            None => apps.push(vec![command]),
        }
    }
    let mut lines = Vec::new();
    for app in apps {
        lines.push(Line::App {
            name: app[0].app_name.clone(),
            icon: app[0].app_icon.clone(),
        });
        lines.extend(app.into_iter().map(Line::Command));
    }
    lines
}

fn app_row(w: &Window, name: &str, icon: Option<&str>) -> El {
    let face = w
        .icon(icon, 24.0, 12.0)
        .unwrap_or_else(|| initials(&w.look, name, 24.0));
    let mut line = row()
        .w_full()
        .h(APP_H)
        .px(8.0)
        .gap(8.0)
        .items_center()
        .child(face)
        .child(
            text(name.to_owned())
                .font(type_::NAME)
                .color(w.look.text)
                .truncate(),
        );
    if let Some(address) = icon {
        let address = address.to_owned();
        line = line.on_visible(move |w: &mut Window, shown, _| {
            if shown {
                let urls = w.missing(std::iter::once(address.as_str()));
                w.load(urls);
            }
        });
    }
    line
}

/// Two apps may share a command's name, so a row is keyed by its id and
/// subcommand.
fn command_key(command: &SlashCommand) -> String {
    let mut key = format!("composer/apps/command/{}", command.command);
    for part in &command.path {
        key.push('/');
        key.push_str(part);
    }
    key
}

fn command_row(w: &Window, command: &SlashCommand) -> El {
    let look = &w.look;
    let title = format!("/{}", command.name);
    let mut words = col().grow(1.0).min_w(0.0).gap(1.0).child(
        text(title.clone())
            .font(type_::MENU)
            .color(look.text)
            .truncate(),
    );
    if !command.description.is_empty() {
        words = words.child(
            text(command.description.clone())
                .font(type_::SMALL)
                .color(look.muted)
                .truncate(),
        );
    }
    let id = command.command.clone();
    let path = command.path.clone();
    row()
        .key(command_key(command))
        .role("button")
        .label(&title)
        .focusable(true)
        .w_full()
        .h(COMMAND_H)
        .pl(40.0)
        .pr(8.0)
        .items_center()
        .radius(8.0)
        .hover(look.hover)
        .on_press(move |w: &mut Window, tx: &mut Tx| choose(w, id.clone(), path.clone(), tx))
        .child(words)
}

fn choose(w: &mut Window, command: String, path: Vec<String>, tx: &mut Tx) {
    // What was typed since the composer last told it.
    w.sync_composer();
    w.dispatch(Action::Overlay(OverlayAction::WriteCommand {
        command,
        path,
    }));
    w.sync_composer();
    close(w);
    tx.focus_when_shown("composer", false);
}
