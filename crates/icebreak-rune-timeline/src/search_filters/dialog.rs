//! The Filters dialog's view: a labelled field each, the chosen values as
//! chips in a box that opens on a search and the options for it, the date
//! rows with their calendar, and the foot with Clear Filters and Apply.

use crate::search_filters::WindowSearchFilters;
use icebreak_rune_kit::icons;
use icebreak_text::i18n::tr;
use rune::{Align, El, ScrollSpec, col, el, row, text, text_input};

use super::{
    Chosen, Event, Face, Field, Filters, capitalized,
    dialog_fields::{dates, dropbox, pinned},
    server_of,
};
use icebreak_rune_kit::{
    chrome::modal,
    look::type_,
    widgets::{Kind, button, small_button},
    window::Window,
};

const WIDTH: f32 = 560.0;
pub(super) const QUERY: &str = "search/filters/query";

pub fn view(w: &Window) -> Option<El> {
    let filters = w.areas.search.filters.as_ref()?;
    let look = &w.look;
    let state = w.client.state();
    let server = server_of(state);
    let in_server = server.is_some();
    let own = state
        .discord()
        .username
        .clone()
        .or_else(|| state.discord().name.clone())
        .unwrap_or_else(|| "username".to_owned());
    let here = state
        .selected_room()
        .filter(|room| !room.direct)
        .map_or_else(|| "general".to_owned(), |room| room.name.clone());
    let words = |values: &[String]| -> Vec<Chosen> {
        values
            .iter()
            .map(|value| Chosen {
                value: value.clone(),
                label: capitalized(value),
                face: None,
            })
            .collect()
    };
    let multi = |field: Field, label: &str, sublabel: &str, hint: String, chosen: Vec<Chosen>| {
        labelled(
            w,
            label,
            sublabel,
            chooser(w, filters, field, hint, chosen, server.as_deref()),
        )
    };
    let mut fields = col().w_full().gap(20.0).child(multi(
        Field::From,
        tr("From"),
        tr("Sent by any of the selected users"),
        format!("ex. {own}"),
        filters.from.clone(),
    ));
    if in_server {
        fields = fields.child(multi(
            Field::In,
            tr("In"),
            tr("Sent in any of the selected channels"),
            format!("ex. {here}"),
            filters.channels.clone(),
        ));
    }
    fields = fields
        .child(multi(
            Field::Has,
            tr("Has"),
            tr("Includes any of the selected types of data"),
            tr("Any content").to_owned(),
            words(&filters.has),
        ))
        .child(multi(
            Field::Mentions,
            tr("Mentions"),
            tr("Mentions any of the selected users"),
            format!("ex. {own}"),
            filters.mentions.clone(),
        ))
        .child(labelled(
            w,
            tr("Date"),
            tr("When the message was sent"),
            dates(w, filters),
        ))
        .child(multi(
            Field::AuthorType,
            tr("Author Type"),
            tr("Sent by any of the selected types of author"),
            "ex. Bot".to_owned(),
            words(&filters.authors),
        ));
    fields = fields.child(labelled(
        w,
        tr("Pinned"),
        tr("If the message is pinned or not"),
        pinned(w, filters),
    ));

    let count = filters.count(in_server);
    let clear_label = if count == 0 {
        tr("Clear Filters").to_owned()
    } else {
        icebreak_text::i18n::fill(tr("Clear Filters ({})"), &[&count])
    };
    let changed = filters.changed(in_server);
    let mut foot = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .child(button(
            look,
            "search/filters/clear",
            &clear_label,
            Kind::Plain,
            (count > 0).then_some((|w| w.filters_event(Event::Clear)) as fn(&mut Window)),
        ))
        .child(el().grow(1.0))
        .child(button(
            look,
            "search/filters/cancel",
            tr("Cancel"),
            Kind::Plain,
            Some(close),
        ))
        .child(button(
            look,
            "search/filters/apply",
            tr("Apply Filters"),
            Kind::Primary,
            changed.then_some(Window::apply_filters as fn(&mut Window)),
        ));
    if w.compact() {
        foot = foot.flex_wrap();
    }
    let head = row()
        .w_full()
        .items_center()
        .child(
            text(tr("Filters"))
                .font(type_::TITLE)
                .color(look.text)
                .grow(1.0),
        )
        .child(
            row()
                .key("search/filters/close")
                .role("button")
                .label(tr("Close"))
                .help(tr("Close"))
                .focusable(true)
                .size(32.0, 32.0)
                .center()
                .radius(6.0)
                .hover(look.hover)
                .child(rune::icon(&icons::X, 18.0).color(look.secondary))
                .on_press(close),
        );
    let mut card = col()
        .key("search/filters")
        .w(w.card_width(WIDTH))
        .padding(if w.compact() { 16.0 } else { 24.0 })
        .gap(20.0)
        .radius(12.0)
        .fill(look.raised)
        .border(1.0, look.line)
        .child(head)
        .child(
            col()
                .w_full()
                .max_h(480.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(fields),
        )
        .child(foot);
    // A phone's card is no taller than what shows: the fields scroll.
    if w.compact() {
        card = card.max_h(w.card_height(f32::MAX)).min_h(0.0);
    }
    let dialog = modal::backdrop("search/filters", w.clear(card), close);
    if !filters.too_long {
        return Some(dialog);
    }
    let note = col()
        .key("search/filters/long")
        .w(w.card_width(440.0))
        .padding(24.0)
        .gap(12.0)
        .radius(12.0)
        .fill(look.raised)
        .border(1.0, look.line)
        .child(
            text(tr("Unable to add filter"))
                .font(type_::TITLE)
                .color(look.text),
        )
        .child(modal::words(
            w,
            tr("You have reached the maximum length for a search query."),
        ))
        .child(row().w_full().child(el().grow(1.0)).child(small_button(
            look,
            "search/filters/back",
            tr("Back to editing"),
            Kind::Primary,
            |w| w.filters_event(Event::Back),
        )));
    Some(
        el().w_full()
            .h_full()
            .absolute(0.0, 0.0)
            .child(dialog)
            .child(modal::backdrop("search/filters/long", w.clear(note), |w| {
                w.filters_event(Event::Back);
            })),
    )
}

fn close(w: &mut Window) {
    w.areas.search.filters = None;
}

/// A field's label and what it's for, over its control.
fn labelled(w: &Window, label: &str, sublabel: &str, control: El) -> El {
    let look = &w.look;
    col()
        .w_full()
        .gap(2.0)
        .child(text(label.to_owned()).font(type_::HEADING).color(look.text))
        .child(
            text(sublabel.to_owned())
                .font(type_::SMALL)
                .color(look.secondary),
        )
        .child(el().h(4.0))
        .child(control)
}

/// A field that takes several: what's chosen as chips in a box, which a
/// click opens on a search and the options for it.
fn chooser(
    w: &Window,
    filters: &Filters,
    field: Field,
    placeholder: String,
    chosen: Vec<Chosen>,
    server: Option<&str>,
) -> El {
    let look = &w.look;
    let open = filters.open == Some(field);
    let mut chips = row().w_full().gap(6.0).items_center().flex_wrap();
    for (index, value) in chosen.iter().enumerate() {
        chips = chips.child(chip(w, field, index, value));
    }
    if chosen.is_empty() && !open {
        chips = chips.child(text(placeholder.clone()).font(type_::ROW).color(look.muted));
    }
    let boxed = dropbox(
        w,
        format!("search/filters/{}", field.key()),
        open,
        chips,
        field,
    );
    if !open {
        return boxed;
    }
    let ui = &w.areas.search;
    let search = text_input(&ui.query, type_::ROW)
        .key(QUERY)
        .label(&placeholder)
        .placeholder(&placeholder, look.faint)
        .align_y(Align::Center)
        .color(look.text)
        .w_full()
        .h(34.0)
        .px(10.0)
        .radius(6.0)
        .fill(look.field)
        .on_edit(|w: &mut Window| &mut w.areas.search.query)
        .on_submit(|w: &mut Window, _| w.filters_event(Event::Add(0)));
    let mut list = col().w_full().padding(6.0).gap(2.0).child(search);
    let options = filters.options(w.client.state(), server, &ui.query.text);
    if options.is_empty() {
        list = list.child(
            row()
                .px(12.0)
                .py(8.0)
                .child(text(tr("No results")).font(type_::SMALL).color(look.muted)),
        );
    }
    for (index, option) in options.iter().enumerate() {
        let face = match &option.face {
            Some(face @ (Face::Person { .. } | Face::Channel { .. })) => option_face(w, face),
            _ => text(option.label.clone())
                .font(type_::NAME)
                .color(look.text)
                .truncate(),
        };
        list = list.child(
            row()
                .key(format!("search/filters/{}/option/{index}", field.key()))
                .role("button")
                .label(option.label.as_str())
                .focusable(true)
                .w_full()
                .h(32.0)
                .px(8.0)
                .items_center()
                .radius(4.0)
                .hover(look.hover)
                .child(face)
                .on_press(move |w: &mut Window| w.filters_event(Event::Add(index))),
        );
    }
    col().w_full().gap(4.0).child(boxed).child(
        col()
            .w_full()
            .radius(8.0)
            .fill(look.sidebar)
            .border(1.0, look.line)
            .child(list),
    )
}

/// A chosen value's chip: its avatar or mark, its name, and an x that lets
/// it go.
fn chip(w: &Window, field: Field, index: usize, chosen: &Chosen) -> El {
    let look = &w.look;
    let mut line = row()
        .gap(4.0)
        .px(6.0)
        .py(2.0)
        .items_center()
        .radius(4.0)
        .fill(look.active);
    match &chosen.face {
        Some(Face::Person { name, avatar, .. }) => {
            line = line.child(
                w.icon(avatar.as_deref(), 16.0, 8.0)
                    .unwrap_or_else(|| icebreak_rune_kit::widgets::initials(look, name, 16.0)),
            );
        }
        Some(Face::Channel { .. }) => {
            line = line.child(text("#").font(type_::SMALL).color(look.secondary));
        }
        _ => {}
    }
    line.child(
        text(chosen.label.clone())
            .font(type_::NAME)
            .color(look.text),
    )
    .child(
        row()
            .key(format!("search/filters/{}/remove/{index}", field.key()))
            .role("button")
            .label(icebreak_text::i18n::fill(tr("Remove {}"), &[&chosen.label]))
            .focusable(true)
            .size(18.0, 18.0)
            .center()
            .radius(4.0)
            .hover(look.hover)
            .child(rune::icon(&icons::X, 14.0).color(look.secondary))
            .on_press(move |w: &mut Window| w.filters_event(Event::Remove(field, index))),
    )
}

fn option_face(w: &Window, face: &Face) -> El {
    let look = &w.look;
    match face {
        Face::Person {
            name,
            username,
            avatar,
        } => row()
            .gap(8.0)
            .items_center()
            .child(
                w.icon(avatar.as_deref(), 20.0, 10.0)
                    .unwrap_or_else(|| icebreak_rune_kit::widgets::initials(look, name, 20.0)),
            )
            .child(
                text(name.clone())
                    .font(type_::NAME)
                    .color(look.text)
                    .truncate(),
            )
            .child(
                text(username.clone())
                    .font(type_::SMALL)
                    .color(look.muted)
                    .truncate(),
            ),
        Face::Channel { name } => row()
            .gap(8.0)
            .items_center()
            .child(text("#").font(type_::ROW).color(look.secondary))
            .child(
                text(name.clone())
                    .font(type_::NAME)
                    .color(look.text)
                    .truncate(),
            ),
        Face::Word => el(),
    }
}
