//! Slash commands in the composer: the popup list of matching commands (or
//! the focused option's suggestions) and the option pills over the input.
//! Typing `/` and each option's text flows through `Action::SetDraft`;
//! `Action::Send` runs the command.

use icebreak_app_account::prelude::*;
use icebreak_app_state::{Action, CommandRow, OverlayAction};
use icebreak_rune_kit::icons;
use icebreak_text::i18n::{self, tr};
use rune::{El, ScrollSpec, Tx, col, el, row, text};

use icebreak_rune_kit::widgets::small_button;
use icebreak_rune_kit::{
    look::{Look, type_},
    window::Window,
};

const LIST_MAX_H: f32 = 260.0;

pub trait WindowCommands {
    /// Tab / Shift+Tab cycles between the active slash command's options.
    fn step_command_option(&mut self, back: bool) -> bool;
    /// Open the file picker for a slash command's attachment option.
    fn pick_command_file(&mut self, index: usize);
}

impl WindowCommands for Window {
    fn step_command_option(&mut self, back: bool) -> bool {
        let Some(command) = self.client.state().command_draft() else {
            return false;
        };
        let count = command.options.len();
        if count == 0 {
            return false;
        }
        let next = if back {
            (command.focused + count - 1) % count
        } else {
            (command.focused + 1) % count
        };
        self.dispatch(Action::Overlay(OverlayAction::FocusCommandOption(next)));
        true
    }

    fn pick_command_file(&mut self, index: usize) {
        self.ask(icebreak_rune_kit::dialogs::Ask::CommandFile(index));
    }
}

/// Placeholder for the composer while writing a slash command's option.
pub fn placeholder(w: &Window) -> Option<String> {
    let command = w.client.state().command_draft()?;
    Some(match command.options.get(command.focused) {
        None => i18n::fill(tr("Press Enter to run /{}"), &[&command.name]),
        Some(option) if option.is_attachment() => {
            i18n::fill(tr("Press Enter to choose a file for {}"), &[&option.name])
        }
        Some(option) => option.description.clone(),
    })
}

/// Popup list of commands matching `/` or values for the focused option.
pub fn list_bar(w: &Window) -> Option<El> {
    let state = w.client.state();
    let rows = w.client.app.command_rows();
    let heading = w.client.app.command_heading(&rows);
    let commands = state.command_draft().is_none();
    let open = if commands {
        !heading.is_empty()
    } else {
        !rows.is_empty()
    };
    if !open {
        return None;
    }
    let look = &w.look;
    let mut list = col().w_full().gap(2.0);
    for (index, item) in rows.iter().take(40).enumerate() {
        list = list.child(command_row(w, look, index, item, commands));
    }
    let mut card = col()
        .key("commands/list")
        .w_full()
        .padding(6.0)
        .gap(4.0)
        .radius(8.0)
        .fill(look.raised)
        .child(
            text(heading)
                .font(type_::HEADING)
                .color(look.muted)
                .px(8.0)
                .py(2.0),
        );
    if !rows.is_empty() {
        card = card.child(
            col()
                .w_full()
                .max_h(LIST_MAX_H)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(list),
        );
    }
    Some(col().w_full().px(16.0).pb(6.0).child(card))
}

fn command_row(w: &Window, look: &Look, index: usize, item: &CommandRow, commands: bool) -> El {
    let title = if commands {
        format!("/{}", item.name)
    } else {
        item.name.clone()
    };
    let badge = w.icon(item.icon.as_deref(), 22.0, 11.0).unwrap_or_else(|| {
        el().size(22.0, 22.0)
            .center()
            .radius(11.0)
            .fill(look.accent.alpha(0.2))
            .child(
                text(if commands { "/" } else { "•" })
                    .font(type_::SMALL)
                    .color(look.accent),
            )
    });
    let mut words = col().grow(1.0).min_w(0.0).gap(1.0).child(
        text(title.clone())
            .font(type_::NAME)
            .color(look.text)
            .truncate(),
    );
    if !item.description.is_empty() {
        words = words.child(
            text(item.description.clone())
                .font(type_::SMALL)
                .color(look.muted)
                .truncate(),
        );
    }
    let mut r = row()
        .key(format!("commands/row/{index}"))
        .role("button")
        .label(&title)
        .focusable(true)
        .w_full()
        .px(8.0)
        .py(6.0)
        .gap(8.0)
        .items_center()
        .radius(6.0)
        .hover(look.hover)
        .on_press(move |w: &mut Window, tx: &mut Tx| {
            w.dispatch(Action::Overlay(OverlayAction::PickCommand(index)));
            tx.focus_when_shown("composer", false);
        })
        .child(badge)
        .child(words);
    if let Some(address) = item.icon.clone() {
        r = r.on_visible(move |w: &mut Window, shown, _| {
            if shown {
                let urls = w.missing(std::iter::once(address.as_str()));
                w.load(urls);
            }
        });
    }
    if !item.app.is_empty() {
        r = r.child(
            text(item.app.clone())
                .font(type_::SMALL)
                .color(look.faint)
                .truncate(),
        );
    }
    r
}

/// Option pills shown above the composer text while filling out a command.
pub fn pills_bar(w: &Window) -> Option<El> {
    let state = w.client.state();
    let command = state.command_draft()?;
    let look = &w.look;
    let errors = state.option_errors(command);

    let mut pills = row()
        .key("commands/pills")
        .w_full()
        .px(16.0)
        .pb(6.0)
        .gap(6.0)
        .items_center()
        .flex_wrap()
        .child(
            row()
                .px(8.0)
                .py(4.0)
                .radius(6.0)
                .fill(look.accent.alpha(0.2))
                .child(
                    text(format!("/{}", command.name))
                        .font(type_::NAME)
                        .color(look.accent),
                ),
        );

    for (index, (option, error)) in command.options.iter().zip(errors).enumerate() {
        let focused = index == command.focused;
        let shown = option.shown();
        let mut label = if shown.is_empty() {
            format!("{}:", option.name)
        } else {
            format!("{}: {shown}", option.name)
        };
        if let Some(err) = &error {
            label.push_str(" (");
            label.push_str(err);
            label.push(')');
        }
        let is_file = option.is_attachment();
        let kind = if error.is_some() {
            icebreak_rune_kit::widgets::Kind::Danger
        } else if focused {
            icebreak_rune_kit::widgets::Kind::Primary
        } else {
            icebreak_rune_kit::widgets::Kind::Plain
        };
        pills = pills.child(
            small_button(
                look,
                format!("commands/pill/{index}"),
                label,
                kind,
                move |w| {
                    if is_file {
                        w.pick_command_file(index);
                    } else {
                        w.dispatch(Action::Overlay(OverlayAction::FocusCommandOption(index)));
                    }
                },
            )
            .label(&option.name),
        );
    }

    pills = pills.child(
        icons::icon_button(
            look,
            "commands/cancel",
            &icons::X,
            tr("Cancel"),
            icebreak_rune_kit::widgets::Kind::Plain,
            |w| {
                w.dispatch(Action::Overlay(OverlayAction::CloseCommand(false)));
            },
        )
        .label(tr("Cancel")),
    );

    Some(pills)
}
