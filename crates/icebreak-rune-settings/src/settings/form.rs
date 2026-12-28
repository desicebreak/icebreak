//! What Settings' pages are made of: a card of settings under its title,
//! a setting's row as the catalog has it (its name, the line saying what
//! it does, and the rest behind its info button), its switch, a stepper,
//! a choice of a few, and a note.

use icebreak_rune_kit::icons;
use icebreak_text::i18n::tr;
use rune::{El, col, el, row, text};

use super::{
    catalog::{Card, Key, keys},
    restore,
};
use icebreak_rune_kit::{
    look::type_,
    segments::{self, Segment},
    widgets::{Kind, small_button},
    window::Window,
};

/// A card as the table has it: its title, Reset while one of its settings
/// isn't at its default, and for a card that folds, its title opening and
/// closing it. A card with no rows draws nothing.
pub(super) fn card(w: &Window, card: Card, rows: Vec<El>) -> El {
    card_with(w, card, None, rows)
}

/// A [`card`] with a button of its own before Reset.
pub(super) fn card_with(w: &Window, card: Card, own: Option<El>, rows: Vec<El>) -> El {
    if rows.is_empty() {
        return el();
    }
    let look = &w.look;
    let changed = keys(card).any(|key| !restore::at_default(w, key));
    let slug = format!("{card:?}").to_lowercase();
    let folds = card.folds();
    let open = !folds || w.areas.settings.unfolded.contains(&card);
    let mut head = title_row(w, tr(card.title()));
    if folds {
        head = head
            .key(format!("settings/card/{slug}"))
            .role("button")
            .label(tr(card.title()))
            .focusable(true)
            .on_press(move |w: &mut Window| {
                let folds = &mut w.areas.settings.unfolded;
                match folds.iter().position(|c| *c == card) {
                    Some(at) => {
                        folds.swap_remove(at);
                    }
                    None => folds.push(card),
                }
            });
        if changed && !open {
            head = head.child(el().size(8.0, 8.0).radius(4.0).fill(look.accent));
        }
        head = head.child(
            rune::icon(
                if open {
                    &icons::CHEVRON_DOWN
                } else {
                    &icons::CHEVRON_RIGHT
                },
                16.0,
            )
            .color(look.muted),
        );
    }
    if let Some(own) = own {
        head = head.child(own);
    }
    if changed && open {
        head = head.child(small_button(
            look,
            format!("settings/reset/{slug}"),
            tr("Reset"),
            Kind::Plain,
            move |w| restore::card(w, card),
        ));
    }
    let mut out = group().child(super::anchors::watch(card, head));
    if open {
        out = out.child(rows_box(rows));
    }
    out.key(super::anchors::key(card))
}

/// A card under a title of its own, not the table's.
pub(super) fn titled(w: &Window, title: &str, rows: Vec<El>) -> El {
    if rows.is_empty() {
        return el();
    }
    group().child(title_row(w, title)).child(rows_box(rows))
}

/// Rows with no title over them, a page's only ones.
pub(super) fn untitled(rows: Vec<El>) -> El {
    group().child(rows_box(rows))
}

/// What a card's rows are inset by, which the card is wider than the column
/// by on each side, so that their words line up with it.
const INSET: f32 = 12.0;

/// A group of rows under its head.
fn group() -> El {
    // Stretched by the page, not `w_full`, for the margins to widen it.
    col().mx(-INSET).gap(14.0)
}

/// A group's title, and room at its end for its buttons.
pub(super) fn title_row(w: &Window, title: &str) -> El {
    row()
        .w_full()
        .min_h(40.0)
        .px(INSET)
        .gap(8.0)
        .items_center()
        .child(
            text(title.to_owned())
                .font(type_::CARD)
                .color(w.look.text)
                .grow(1.0),
        )
}

fn rows_box(rows: Vec<El>) -> El {
    let mut body = col().w_full().gap(8.0);
    for row in rows {
        body = body.child(row);
    }
    body
}

/// `key`'s row: its name, what it does, its info button and the rest
/// when that's open, and `end`, its control. A row a search led to shows
/// it.
pub(super) fn setting(w: &Window, id: &str, key: Key, end: Option<El>) -> El {
    setting_below(w, id, key, end, None)
}

/// A [`setting`] with something under it: a list, a meter, a note.
pub(super) fn setting_below(
    w: &Window,
    id: &str,
    key: Key,
    end: Option<El>,
    below: Option<El>,
) -> El {
    setting_with(w, id, key, Words::default(), end, below)
}

/// A row's own words in place of the table's: what it does now, or the
/// rest behind its info button.
#[derive(Default)]
pub(super) struct Words<'a> {
    pub hint: Option<&'a str>,
    pub more: Option<&'a str>,
}

/// A [`setting_below`] with words of its own.
pub(super) fn setting_with(
    w: &Window,
    id: &str,
    key: Key,
    words: Words<'_>,
    end: Option<El>,
    below: Option<El>,
) -> El {
    let hint = words.hint.unwrap_or_else(|| tr(key.entry().hint));
    let more_text = words.more.unwrap_or_else(|| tr(key.entry().more));
    let look = &w.look;
    let entry = key.entry();
    let open = w.areas.settings.more == Some(key);
    let mut name = row().w_full().gap(6.0).items_center().child(
        text(tr(entry.label))
            .font(type_::ROW)
            .color(look.text)
            .wrap(),
    );
    if !more_text.is_empty() {
        name = name.child(
            el().key(format!("{id}/more"))
                .role("button")
                .label(tr("More"))
                .focusable(true)
                .size(18.0, 18.0)
                .radius(9.0)
                .center()
                .fill(if open { look.accent } else { look.hover })
                .on_press(move |w: &mut Window| {
                    let more = &mut w.areas.settings.more;
                    *more = if *more == Some(key) { None } else { Some(key) };
                })
                .child(text("i").font(type_::SMALL).color(if open {
                    look.on_accent
                } else {
                    look.secondary
                })),
        );
    }
    let mut words = col().grow(1.0).min_w(0.0).gap(2.0).child(name);
    if !hint.is_empty() {
        words = words.child(
            text(hint)
                .font(type_::SMALL)
                .color(look.muted)
                .w_full()
                .wrap(),
        );
    }
    if open {
        words = words.child(
            text(more_text)
                .key(format!("{id}/more-text"))
                .font(type_::SMALL)
                .color(look.secondary)
                .w_full()
                .wrap(),
        );
    }
    plain(
        w,
        id,
        words,
        end,
        below,
        w.areas.settings.found == Some(key),
    )
}

/// A row that isn't the table's: `label`, a `hint` under it, and `end`.
pub(super) fn line_row(w: &Window, id: &str, label: &str, hint: &str, end: Option<El>) -> El {
    let look = &w.look;
    let mut words = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(text(label).font(type_::ROW).color(look.text).wrap());
    if !hint.is_empty() {
        words = words.child(
            text(hint)
                .font(type_::SMALL)
                .color(look.muted)
                .w_full()
                .wrap(),
        );
    }
    plain(w, id, words, end, None, false)
}

fn plain(w: &Window, id: &str, words: El, end: Option<El>, below: Option<El>, found: bool) -> El {
    let look = &w.look;
    let mut line = row().w_full().gap(12.0).items_center().child(words);
    if let Some(end) = end {
        line = line.child(end);
    }
    let mut out = col()
        .key(id)
        .w_full()
        .px(12.0)
        .py(10.0)
        .gap(8.0)
        .radius(8.0)
        .child(line);
    if found {
        out = out.border(1.0, look.accent);
    }
    if let Some(below) = below {
        out = out.child(below);
    }
    out
}

/// `key`'s row with a switch: the row turns it.
pub(super) fn switch(
    w: &Window,
    id: &str,
    key: Key,
    on: bool,
    turn: impl Fn(&mut Window) + 'static,
) -> El {
    switch_with(w, id, key, Words::default(), on, turn)
}

/// A [`switch`] with words of its own.
pub(super) fn switch_with(
    w: &Window,
    id: &str,
    key: Key,
    words: Words<'_>,
    on: bool,
    turn: impl Fn(&mut Window) + 'static,
) -> El {
    let look = &w.look;
    let row = setting_with(w, id, key, words, Some(pill(w, on)), None);
    row.role("button")
        .label(tr(key.entry().label))
        .focusable(true)
        .hover(look.hover)
        .on_press(turn)
}

/// A [`line_row`] with a switch: the row turns it.
pub(super) fn toggle_row(
    w: &Window,
    id: &str,
    label: &str,
    hint: &str,
    on: bool,
    turn: impl Fn(&mut Window) + 'static,
) -> El {
    line_row(w, id, label, hint, Some(pill(w, on)))
        .role("button")
        .label(label)
        .focusable(true)
        .hover(w.look.hover)
        .on_press(turn)
}

/// A switch's track and knob.
pub(super) fn pill(w: &Window, on: bool) -> El {
    icebreak_rune_kit::form::track(&w.look, on)
}

/// A value with − and + on each side: `id/down`, `id/up`.
pub(super) fn stepper(
    w: &Window,
    id: &str,
    value: String,
    down: impl Fn(&mut Window) + 'static,
    up: impl Fn(&mut Window) + 'static,
) -> El {
    let look = &w.look;
    row()
        .gap(6.0)
        .items_center()
        .child(icons::icon_button(
            look,
            format!("{id}/down"),
            &icons::MINUS,
            tr("Less"),
            Kind::Plain,
            down,
        ))
        .child(
            row().min_w(48.0).center().child(
                text(value)
                    .key(format!("{id}/value"))
                    .font(type_::ROW)
                    .color(look.secondary),
            ),
        )
        .child(icons::icon_button(
            look,
            format!("{id}/up"),
            &icons::ADD,
            tr("More"),
            Kind::Plain,
            up,
        ))
}

/// One of a few, side by side in one card, `current` lit: `id/0`, `id/1`, ….
pub(super) fn choice(
    w: &Window,
    id: &str,
    options: &[&str],
    current: Option<usize>,
    pick: impl Fn(&mut Window, usize) + Clone + 'static,
) -> El {
    segments::bar(w, choices(id, options, current), pick)
}

/// A [`choice`] on a line of its own, its options sharing the width.
pub(super) fn choice_wide(
    w: &Window,
    id: &str,
    options: &[&str],
    current: Option<usize>,
    pick: impl Fn(&mut Window, usize) + Clone + 'static,
) -> El {
    segments::wide(w, choices(id, options, current), pick)
}

fn choices(id: &str, options: &[&str], current: Option<usize>) -> impl Iterator<Item = Segment> {
    options
        .iter()
        .enumerate()
        .map(move |(at, option)| Segment::new(format!("{id}/{at}"), *option, current == Some(at)))
}

/// A line of text between rows: what a setting leaves out, or why.
pub(super) fn note(w: &Window, words: impl Into<String>) -> El {
    text(words.into())
        .font(type_::SMALL)
        .color(w.look.muted)
        .w_full()
        .wrap()
        .px(12.0)
}

/// [`note`] under words that aren't inset, such as a setting's own.
pub(super) fn note_flush(w: &Window, words: impl Into<String>) -> El {
    note(w, words).px(0.0)
}

/// A note that warns.
pub(super) fn warning(w: &Window, words: impl Into<String>) -> El {
    text(words.into())
        .font(type_::SMALL)
        .color(w.look.danger)
        .w_full()
        .wrap()
        .px(12.0)
}
