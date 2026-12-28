//! The popout's view: its rows under their headings, or a date filter's
//! calendar, under the header's box.

use crate::search_filters::WindowSearchFilters;
use crate::search_filters::pick::WindowSearchFiltersPick;
use icebreak_rune_kit::icons;
use icebreak_text::i18n::tr;
use rune::{Align, El, ScrollSpec, Side, Tx, col, el, row, text};

use super::{
    Face, calendar,
    popout::{Row, Shown},
};
use icebreak_rune_kit::{look::type_, window::Window};

/// The popout's width, and a row's height.
const WIDTH: f32 = 356.0;
/// How far inside the box's right edge the popout ends.
const INSET: f32 = 4.0;
const ROW: f32 = 46.0;

/// Opens the Filters dialog (More filters, Add search filters).
pub fn open_dialog(w: &mut Window) {
    w.open_filters();
}

/// One row's face: what it says.
fn row_face(w: &Window, found: &Row) -> El {
    let look = &w.look;
    let label = |label: &str| {
        text(label.to_owned())
            .font(type_::NAME)
            .color(look.text)
            .truncate()
    };
    let aside = |words: String| text(words).font(type_::SMALL).color(look.muted).truncate();
    let hint = |words: String| {
        text(words)
            .font(rune::TextStyle::new(13.0, 500.0))
            .color(look.muted)
            .truncate()
    };
    let filter = |icon: &'static rune::Icon, name: &str, hint: El| {
        row()
            .w_full()
            .items_center()
            .gap(8.0)
            .child(icons::draw(icon, 18.0, look.secondary))
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .child(
                        text(name)
                            .font(rune::TextStyle::new(13.0, 600.0))
                            .color(look.text)
                            .truncate(),
                    )
                    .child(hint),
            )
    };
    match found {
        Row::SearchFor(query) => row_of([
            text(tr("Search for")).font(type_::ROW).color(look.text),
            text(query.clone()).font(type_::NAME).color(look.text),
        ]),
        Row::Key {
            key,
            label: name,
            hint: value,
        } => filter(
            match *key {
                "from:" => &icons::USER,
                "in:" => &icons::HASH,
                "mentions:" => &icons::AT_SIGN,
                _ => &icons::PAPERCLIP,
            },
            name,
            row()
                .w_full()
                .gap(4.0)
                .child(
                    text(*key)
                        .font(rune::TextStyle::new(13.0, 600.0))
                        .color(look.secondary),
                )
                .child(hint((*value).to_owned()).min_w(0.0)),
        ),
        Row::Turn { face, filter, .. } => face_view(w, face, Some(filter.key())),
        Row::Answer { face, value, .. } => match face {
            Face::Word => label(value),
            face => face_view(w, face, None),
        },
        Row::MoreFilters => filter(
            &icons::FILTERS_HORIZONTAL,
            tr("More filters"),
            hint(tr("dates, author type, and more").to_owned()),
        ),
        Row::AddFilters => row_of([
            text("+").font(type_::ROW).color(look.secondary),
            label(tr("Add search filters")),
        ]),
        Row::History(query) => row_of([
            rune::icon(&icons::SEARCH, 16.0).color(look.muted),
            text(query.clone())
                .font(type_::ROW)
                .color(look.text)
                .truncate(),
        ]),
        Row::Jump {
            name,
            detail,
            avatar,
            ..
        } => row()
            .gap(8.0)
            .items_center()
            .child(
                w.icon(avatar.as_deref(), 20.0, 10.0)
                    .unwrap_or_else(|| icebreak_rune_kit::widgets::initials(look, name, 20.0)),
            )
            .child(label(name).grow(1.0))
            .child(aside((*detail).to_owned())),
    }
}

fn row_of<const N: usize>(parts: [El; N]) -> El {
    row().gap(8.0).items_center().w_full().children(parts)
}

/// A person's or channel's row: avatar or mark, the name, and muted after
/// it the username, or with a word made a filter, the filter's key.
fn face_view(w: &Window, face: &Face, key: Option<&'static str>) -> El {
    let look = &w.look;
    let (mark, name, detail) = match face {
        Face::Person {
            name,
            username,
            avatar,
        } => (
            w.icon(avatar.as_deref(), 20.0, 10.0)
                .unwrap_or_else(|| icebreak_rune_kit::widgets::initials(look, name, 20.0)),
            name.clone(),
            Some(username.clone()),
        ),
        Face::Channel { name } => (
            text("#").font(type_::ROW).color(look.muted),
            name.clone(),
            None,
        ),
        Face::Word => (el(), String::new(), None),
    };
    let detail = match key {
        Some(key) => Some(format!("{key} {}", detail.unwrap_or_else(|| name.clone()))),
        None => detail,
    };
    let mut line = row()
        .gap(8.0)
        .items_center()
        .child(mark)
        .child(text(name).font(type_::NAME).color(look.text).truncate());
    if let Some(detail) = detail {
        line = line.child(text(detail).font(type_::SMALL).color(look.muted).truncate());
    }
    line
}

/// The popout, under the box, its right edge level with the box's.
pub fn overlay(w: &Window) -> Option<El> {
    let look = &w.look;
    let ui = &w.areas.search;
    if ui.hidden || ui.filters.is_some() {
        return None;
    }
    let body = match w.popout()? {
        Shown::Rows(groups) => {
            let mut list = col().w_full().gap(2.0);
            let mut index = 0;
            for (number, group) in groups.iter().enumerate() {
                if number > 0 {
                    list = list.child(el().h(6.0));
                }
                if let Some(heading) = group.heading {
                    let mut head = row().w_full().h(36.0).px(8.0).items_center().child(
                        text(heading)
                            .font(type_::HEADING)
                            .color(look.secondary)
                            .grow(1.0),
                    );
                    if group.clears {
                        head = head.child(
                            row()
                                .key("search/popout/clear-history")
                                .role("button")
                                .label(tr("Clear Search History"))
                                .help(tr("Clear Search History"))
                                .focusable(true)
                                .size(20.0, 20.0)
                                .center()
                                .radius(8.0)
                                .hover(look.hover)
                                .child(rune::icon(&icons::TRASH, 14.0).color(look.muted))
                                .on_press(|w: &mut Window| {
                                    if let Some(place) = w.client.state().search_place() {
                                        w.areas.search.history.remove(&place);
                                    }
                                }),
                        );
                    }
                    list = list.child(head);
                }
                for found in &group.rows {
                    let lit = ui.lit == Some(index);
                    list = list.child(
                        row()
                            .key(format!("search/popout/{index}"))
                            .role("button")
                            .focusable(true)
                            .w_full()
                            .h(ROW)
                            .px(8.0)
                            .items_center()
                            .radius(4.0)
                            .fill(if lit { look.active } else { look.raised })
                            .hover(if lit { look.active } else { look.hover })
                            .on_press(move |w: &mut Window, tx: &mut Tx| {
                                w.pick_search_row(index, tx);
                            })
                            .child(row_face(w, found)),
                    );
                    index += 1;
                }
            }
            col()
                .w_full()
                .max_h(380.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(list)
        }
        Shown::Calendar { .. } => calendar::view(
            w,
            "search/popout",
            ui.month.unwrap_or_else(calendar::this_month),
            |w, day| w.pick_search_day(day),
            |w, by| {
                let (year, month) = w.areas.search.month.unwrap_or_else(calendar::this_month);
                let months = year * 12 + month as i32 - 1 + by;
                w.areas.search.month =
                    Some((months.div_euclid(12), months.rem_euclid(12) as u32 + 1));
            },
        ),
    };
    let card = col()
        .key("search/popout")
        .w_full()
        .padding(8.0)
        .pb(12.0)
        .radius(8.0)
        .fill(look.raised)
        .border(1.0, look.line)
        .child(body);
    Some(
        icebreak_rune_kit::motion::popover(
            col().w(w.card_width(WIDTH) + INSET).pr(INSET).child(card),
            Side::Bottom,
            Align::End,
        )
        .anchored_fit("search/input", Side::Bottom, Align::End, 8.0),
    )
}
