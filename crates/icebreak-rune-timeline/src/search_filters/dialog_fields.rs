//! The Filters dialog's boxes that open: a field's box with its chevron,
//! the dropdowns (a date's kind, Pinned) and the date rows with their
//! calendar.

use crate::search_filters::WindowSearchFilters;
use icebreak_rune_kit::icons;
use icebreak_text::i18n::tr;
use rune::{El, Tx, col, row, text};

use super::{DATE_KINDS, DATES, Event, Field, Filters, calendar, dialog::QUERY};
use icebreak_rune_kit::{
    look::type_,
    widgets::{Kind, small_button},
    window::Window,
};

/// Each date row's trash button, as Discord labels it.
const REMOVE_DATE: [&str; DATES] = [
    "Remove date filter 1",
    "Remove date filter 2",
    "Remove date filter 3",
    "Remove date filter 4",
];

/// A box that opens: what it shows, and a chevron.
pub(super) fn dropbox(w: &Window, key: String, open: bool, shown: El, toggle: Field) -> El {
    let look = &w.look;
    row()
        .key(key)
        .role("button")
        .focusable(true)
        .w_full()
        .min_h(40.0)
        .px(12.0)
        .py(6.0)
        .gap(8.0)
        .items_center()
        .radius(8.0)
        .fill(look.field)
        .border(1.0, if open { look.accent } else { look.line })
        .child(shown.grow(1.0).min_w(0.0))
        .child(
            rune::icon(
                if open {
                    &icons::CHEVRON_UP
                } else {
                    &icons::CHEVRON_DOWN
                },
                16.0,
            )
            .color(look.secondary),
        )
        .on_press(move |w: &mut Window, tx: &mut Tx| {
            w.filters_event(Event::Toggle(toggle));
            if toggle.typed() {
                tx.focus_when_shown(QUERY, false);
            }
        })
}

/// A small dropdown over `labels`: the chosen one, and the list under it.
fn dropdown(
    w: &Window,
    field: Field,
    labels: &[&str],
    chosen: Option<usize>,
    hint: Option<&str>,
    pick: fn(usize) -> Event,
    width: Option<f32>,
) -> El {
    let look = &w.look;
    let open = w.areas.search.filters.as_ref().and_then(|f| f.open) == Some(field);
    let shown = match (chosen.and_then(|at| labels.get(at)), hint) {
        (Some(label), _) => text((*label).to_owned()).font(type_::ROW).color(look.text),
        (None, hint) => text(hint.unwrap_or_default().to_owned())
            .font(type_::ROW)
            .color(look.muted),
    };
    let mut boxed = dropbox(
        w,
        format!("search/filters/{}", field.key()),
        open,
        shown,
        field,
    );
    if let Some(width) = width {
        boxed = boxed.w(width);
    }
    if !open {
        return boxed;
    }
    let mut list = col()
        .w_full()
        .padding(4.0)
        .gap(2.0)
        .radius(6.0)
        .fill(look.sidebar)
        .border(1.0, look.line);
    for (index, label) in labels.iter().enumerate() {
        list = list.child(
            row()
                .key(format!("search/filters/{}/{index}", field.key()))
                .role("option")
                .label(*label)
                .focusable(true)
                .w_full()
                .h(32.0)
                .px(10.0)
                .items_center()
                .radius(4.0)
                .fill(if chosen == Some(index) {
                    look.active
                } else {
                    look.sidebar
                })
                .hover(look.hover)
                .on_press(move |w: &mut Window| w.filters_event(pick(index)))
                .child(text((*label).to_owned()).font(type_::ROW).color(look.text)),
        );
    }
    let mut column = col().gap(4.0).child(boxed).child(list);
    column = match width {
        Some(width) => column.w(width),
        None => column.w_full(),
    };
    column
}

/// Pinned's True or False, with Discord's "ex. True" while unset.
pub(super) fn pinned(w: &Window, filters: &Filters) -> El {
    dropdown(
        w,
        Field::Pinned,
        &["True", "False"],
        filters.pinned.map(|pinned| usize::from(!pinned)),
        Some(tr("ex. True")),
        Event::Pinned,
        None,
    )
}

/// The date rows: Before, After or During, a day from a calendar, and a
/// trash button each; Add date under them, four at most.
pub(super) fn dates(w: &Window, filters: &Filters) -> El {
    let look = &w.look;
    let mut rows = col().w_full().gap(8.0);
    let kinds: Vec<&str> = DATE_KINDS.iter().map(|(_, name)| *name).collect();
    for (index, (filter, day)) in filters.dates.iter().enumerate() {
        let kind = DATE_KINDS
            .iter()
            .position(|(kind, _)| kind == filter)
            .unwrap_or(0);
        // The pickers know their row by it: a row's kind and day each
        // open at most one list.
        let pick_kind: fn(usize) -> Event = match index {
            0 => |kind| Event::DateKind(0, kind),
            1 => |kind| Event::DateKind(1, kind),
            2 => |kind| Event::DateKind(2, kind),
            _ => |kind| Event::DateKind(3, kind),
        };
        let kinds_box = dropdown(
            w,
            Field::Kind(index),
            &kinds,
            Some(kind),
            None,
            pick_kind,
            Some(140.0),
        );
        let open = filters.open == Some(Field::Day(index));
        let day_box = dropbox(
            w,
            format!("search/filters/day{index}"),
            open,
            text(day.format("%Y-%m-%d").to_string())
                .font(type_::ROW)
                .color(look.text),
            Field::Day(index),
        );
        let label = REMOVE_DATE[index.min(DATES - 1)];
        let trash = row()
            .key(format!("search/filters/date/{index}/remove"))
            .role("button")
            .label(label)
            .help(label)
            .focusable(true)
            .size(32.0, 32.0)
            .center()
            .radius(6.0)
            .hover(look.hover)
            .child(rune::icon(&icons::TRASH, 16.0).color(look.secondary))
            .on_press(move |w: &mut Window| w.filters_event(Event::RemoveDate(index)));
        rows = rows.child(
            row()
                .w_full()
                .gap(8.0)
                .items_start()
                .child(kinds_box)
                .child(day_box.grow(1.0))
                .child(trash),
        );
        if open {
            let on_day: fn(&mut Window, chrono::NaiveDate) = match index {
                0 => |w, day| w.filters_event(Event::Day(0, day)),
                1 => |w, day| w.filters_event(Event::Day(1, day)),
                2 => |w, day| w.filters_event(Event::Day(2, day)),
                _ => |w, day| w.filters_event(Event::Day(3, day)),
            };
            rows = rows.child(
                col()
                    .w_full()
                    .padding(8.0)
                    .radius(8.0)
                    .fill(look.sidebar)
                    .border(1.0, look.line)
                    .child(calendar::view(
                        w,
                        "search/filters/calendar",
                        filters.month,
                        on_day,
                        |w, by| w.filters_event(Event::Month(by)),
                    )),
            );
        }
    }
    if filters.dates.len() < DATES {
        rows = rows.child(row().child(small_button(
            look,
            "search/filters/add-date",
            tr("Add date"),
            Kind::Plain,
            |w| w.filters_event(Event::AddDate),
        )));
    }
    rows
}
