//! What the account's pages and dialogs share: a dialog over the dimmed
//! window with its head, a card of settings with its rows, and a row of
//! choices for the window's own state.

use crate::icons;
use icebreak_text::i18n::tr;
use rune::{El, ScrollSpec, col, el, row, text};

use crate::{form, widgets::line};
use crate::{
    look::{Look, rgb, type_},
    window::Window,
};

/// `body` as a dialog `width` wide over the dimmed window; a press outside
/// it, or Escape in the area's hook, ends it with `dismiss`. The dialog takes
/// the presses on its own ground, which would otherwise reach the dim. On a
/// phone it is a [`page`], which scrolls.
pub fn modal(w: &Window, key: &str, width: f32, body: El, dismiss: fn(&mut Window)) -> El {
    modal_within(w, key, (width, 640.0), body, dismiss)
}

/// [`modal`], up to `most` points wide and tall.
pub fn modal_within(
    w: &Window,
    key: &str,
    most: (f32, f32),
    body: El,
    dismiss: fn(&mut Window),
) -> El {
    if w.compact() {
        let scrolled = col()
            .key(format!("{key}/page"))
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(body.w_full());
        return page(w, key, scrolled);
    }
    crate::motion::layer(
        el().key(format!("{key}/layer"))
            .w_full()
            .h_full()
            .absolute(0.0, 0.0)
            .child(
                el().key(format!("{key}/backdrop"))
                    .w_full()
                    .h_full()
                    .absolute(0.0, 0.0)
                    .fill(rgb(0x000000).alpha(0.55))
                    .on_press(dismiss),
            )
            .child(
                el().w_full().h_full().center().child(crate::motion::dialog(
                    body.key(key.to_owned())
                        .w(most.0)
                        .max_h(most.1)
                        .min_h(0.0)
                        .on_press(|_: &mut Window| {}),
                )),
            ),
    )
}

/// `body` over the whole window, clear of the system's bars and keyboard:
/// what a large dialog is on a phone.
pub fn page(w: &Window, key: &str, body: El) -> El {
    let [top, right, bottom, left] = w.mobile.layout().inset;
    crate::motion::page(
        col()
            .key(key.to_owned())
            .w_full()
            .h_full()
            .absolute(0.0, 0.0)
            .fill(w.look.sidebar)
            .pt(top)
            .pr(right)
            .pb(bottom)
            .pl(left)
            .on_press(|_: &mut Window| {})
            .child(body),
    )
}

/// The dialog's panel, with the head, then `parts`.
pub fn panel(
    look: &Look,
    title: &str,
    close_key: &str,
    close: fn(&mut Window),
    parts: Vec<El>,
) -> El {
    let head = row()
        .w_full()
        .items_center()
        .child(
            text(title.to_owned())
                .font(type_::TITLE)
                .color(look.text)
                .grow(1.0)
                .truncate(),
        )
        .child(
            row()
                .key(close_key.to_owned())
                .role("button")
                .label(tr("Close"))
                .focusable(true)
                .size(28.0, 28.0)
                .center()
                .radius(14.0)
                .hover(look.hover)
                .on_press(close)
                .child(rune::icon(&icons::X, 18.0).color(look.secondary)),
        );
    parts.into_iter().fold(
        col()
            .padding(20.0)
            .gap(14.0)
            .radius(12.0)
            .fill(look.sidebar)
            .child(head),
        |panel, part| panel.child(part),
    )
}

/// A card of settings with its title, as Settings' pages group them.
pub fn section(look: &Look, title: &str, rows: Vec<El>) -> El {
    let mut card = col().w_full().gap(10.0).child(
        text(title.to_owned())
            .font(type_::HEADING)
            .color(look.muted),
    );
    let mut body = col()
        .w_full()
        .padding(14.0)
        .gap(12.0)
        .radius(8.0)
        .fill(look.raised);
    for (index, part) in rows.into_iter().enumerate() {
        if index > 0 {
            body = body.child(line(look));
        }
        body = body.child(part);
    }
    card = card.child(body);
    card
}

/// A setting: its name, what it does under it, and its control at the end.
pub fn setting(look: &Look, title: &str, hint: Option<&str>, end: Option<El>) -> El {
    let mut words = col().grow(1.0).min_w(0.0).gap(2.0).child(
        text(title.to_owned())
            .font(type_::ROW)
            .color(look.text)
            .w_full()
            .wrap(),
    );
    if let Some(hint) = hint {
        words = words.child(form::note(look, hint));
    }
    let mut line = row().w_full().gap(12.0).items_center().child(words);
    if let Some(end) = end {
        line = line.child(end);
    }
    line
}

/// A row of choices, the chosen one lit; each press runs `choose` with its
/// index.
pub fn choices(
    look: &Look,
    key: &str,
    labels: &[&str],
    chosen: usize,
    choose: fn(&mut Window, usize),
) -> El {
    let mut list = row().w_full().gap(6.0).flex_wrap();
    for (index, label) in labels.iter().enumerate() {
        let on = index == chosen;
        list = list.child(
            row()
                .key(format!("{key}/{index}"))
                .role("button")
                .label(*label)
                .focusable(true)
                .h(30.0)
                .px(12.0)
                .center()
                .radius(6.0)
                .fill(if on { look.accent } else { look.raised })
                .hover(look.hover)
                .on_press(move |w: &mut Window| choose(w, index))
                .child(text((*label).to_owned()).font(type_::SMALL).color(if on {
                    look.on_accent
                } else {
                    look.text
                })),
        );
    }
    list
}

/// Discord's bar over a form that changed: Reset and Save Changes.
pub fn unsaved_bar(
    look: &Look,
    key: &str,
    saving: bool,
    may_reset: bool,
    may_save: bool,
    undo: fn(&mut Window),
    save: fn(&mut Window),
) -> El {
    let label = if saving {
        tr("Saving...")
    } else {
        tr("Save Changes")
    };
    let mut save_button = row()
        .key(format!("{key}/save"))
        .role("button")
        .label(label)
        .focusable(may_save)
        .h(34.0)
        .px(16.0)
        .center()
        .radius(6.0)
        .fill(rgb(0x248046).alpha(if may_save { 1.0 } else { 0.5 }))
        .child(text(label.to_owned()).font(type_::ROW).color(rgb(0xffffff)));
    if may_save {
        save_button = save_button.on_press(save);
    }
    let mut reset = row()
        .key(format!("{key}/reset"))
        .role("button")
        .label(tr("Reset"))
        .focusable(may_reset)
        .h(34.0)
        .px(16.0)
        .center()
        .radius(6.0)
        .fill(look.raised)
        .child(
            text(tr("Reset").to_owned())
                .font(type_::ROW)
                .color(look.text),
        );
    if may_reset {
        reset = reset.hover(look.hover).on_press(undo);
    }
    crate::motion::bar(
        row()
            .key(key.to_owned())
            .w_full()
            .padding(12.0)
            .gap(10.0)
            .items_center()
            .radius(8.0)
            .fill(look.rail)
            .child(
                text(tr("Careful — you have unsaved changes!").to_owned())
                    .font(type_::NAME)
                    .color(look.text)
                    .grow(1.0)
                    .truncate(),
            )
            .child(reset)
            .child(save_button),
    )
}
