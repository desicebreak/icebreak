//! Stickers tab inside the Expression Picker: search box, listed collections
//! (Frequently Used, Favorites, server stickers, default packs), locked
//! indicators for unavailable external stickers, and starring.

use std::sync::Arc;

use icebreak_app_account::prelude::*;
use icebreak_app_state::{Action, AppState, PickerAction};
use icebreak_model::chat::Sticker;
use icebreak_rune_kit::{icons, look::type_, pictures, widgets::initials, window::Window};
use icebreak_text::i18n::tr;
use rune::{Align, Color, El, SurfaceFit, col, el, row, text, text_input};

use super::{
    WindowPicker,
    grid::{self, Grid},
    placeholder_box,
    playing::Tile,
    rows::{self, Rows},
    sticker_cache::{self, StickerItem, StickerMeta, StickerPlan, StickerSection},
    width::{list_width, spread},
};

const TILE: f32 = 96.0;
const ROW_H: f32 = 108.0;

fn rows_of(w: &Window, plan: &StickerPlan, columns: usize) -> Rows {
    Rows::new(
        columns,
        plan.sections
            .iter()
            .map(|section| rows::unfolded(w, &section.name, section.items.len())),
    )
}

/// The pictures of the stickers on screen and near it, and those the rail
/// shows, once for each place the list is at.
pub(super) fn near(w: &mut Window) -> Option<Vec<String>> {
    let plan = sticker_cache::get_or_build(w, w.client.app.discord_nitro());
    let (columns, _) = spread(list_width(w), TILE, 12.);
    rows::to_ask(w, plan.stamp, columns).then(|| {
        let rows = rows_of(w, &plan, columns);
        let tiles = rows.near(&w.picker.rows).flat_map(|(nth, first)| {
            let items = plan.sections[nth].items.iter();
            items.skip(first).take(columns)
        });
        let covers = plan.sections.iter();
        rows::once(
            tiles
                .map(|item| item.sticker.picture.as_str())
                .chain(covers.filter_map(|section| section.cover_picture.as_deref())),
        )
    })
}

/// The stickers' tiles between `from` and `to`, down the list.
pub(super) fn tiles(w: &Window, from: f32, to: f32, each: &mut dyn FnMut(Tile<'_>)) {
    let plan = sticker_cache::get_or_build(w, w.client.app.discord_nitro());
    let (columns, _) = spread(list_width(w), TILE, 12.);
    for (nth, first, y) in rows_of(w, &plan, columns).between(from, to, ROW_H) {
        let items = plan.sections[nth].items.iter().skip(first).take(columns);
        for (at, item) in items.enumerate() {
            each(Tile {
                at: (nth << 32) + first + at,
                y,
                height: TILE,
                src: &item.sticker.picture,
            });
        }
    }
}

pub fn view(w: &Window) -> (El, El) {
    let look = &w.look;
    let state = w.client.state();
    let search = super::search(
        w,
        text_input(&w.picker.sticker_query, type_::ROW)
            .key("picker/sticker/search")
            .label(tr("Find the perfect sticker"))
            .placeholder(tr("Find the perfect sticker"), look.faint)
            .align_y(Align::Center)
            .color(look.text)
            .on_edit(|w: &mut Window| &mut w.picker.sticker_query),
    );

    let nitro = w.client.app.discord_nitro();
    let plan = sticker_cache::get_or_build(w, nitro);
    let mut sections = col().w_full().grow(1.).min_h(0.);
    if let Some(err) = &state.stickers.error {
        sections = sections.child(icebreak_rune_kit::form::error(look, err));
    }
    if state.stickers.loading && plan.sections.is_empty() {
        return (
            search,
            sections.child(text(tr("Loading…")).font(type_::SMALL).color(look.muted)),
        );
    }
    if plan.sections.is_empty() {
        return (
            search,
            sections.child(
                text(tr("No stickers match your search."))
                    .font(type_::SMALL)
                    .color(look.muted),
            ),
        );
    }

    let (columns, gap) = spread(list_width(w), TILE, 12.);

    let mut groups = Grid::new(w);
    let rows = Arc::new(rows_of(w, &plan, columns));
    for (nth, section) in plan.sections.iter().enumerate() {
        let face = section_face(w, section, grid::RAIL, groups.ink(w));
        let key = format!("picker/sticker-row/{}", rows.start(nth));
        groups = groups.shortcut(w, &section.name, face, key);
    }
    if rows.count > 0 {
        let row_of = Arc::clone(&rows);
        let row_plan = Arc::clone(&plan);
        let body = col()
            .key("picker/sticker-rows")
            .w_full()
            .growth(rune::GrowthSpec::default())
            .virtual_rows(
                rows.count,
                ROW_H,
                |_: &Window, index| format!("picker/sticker-row/{index}").into(),
                move |w: &Window, index| {
                    let (nth, first) = row_of.at(index);
                    let section = &row_plan.sections[nth];
                    let Some(offset) = first else {
                        let face = section_face(w, section, grid::HEAD, w.look.text);
                        return row().w_full().child(grid::heading(w, &section.name, face));
                    };
                    let mut line = row().w_full().h(ROW_H).gap(gap);
                    for item in section.items.iter().skip(offset).take(columns) {
                        line = line.child(sticker_tile(w, item));
                    }
                    line
                },
            )
            .on_visible_rows(move |w: &mut Window, range| rows::seen(w, &rows, range));
        groups = groups.append(body);
    }

    let preview = w
        .picker
        .hovered
        .as_deref()
        .or(plan.first.as_deref())
        .and_then(|id| plan.by_id.get(id))
        .map(|meta| sticker_preview(w, meta));
    (
        search,
        sections.child(groups.finish(w, tr("Click a sticker to send it."), preview)),
    )
}

fn section_face(w: &Window, section: &StickerSection, size: f32, ink: Color) -> El {
    let state = w.client.state();
    match section.id.as_str() {
        "favorites" => icons::draw(&icons::STAR_FILLED, size.min(grid::ICON), ink),
        "frequent" => icons::draw(&icons::CLOCK, size.min(grid::ICON), ink),
        _ => state
            .servers
            .iter()
            .find(|server| server.id == section.id)
            .and_then(|server| w.icon(server.icon.as_deref(), size, size / 2.))
            .or_else(|| {
                let pic = section.cover_picture.as_deref()?;
                sticker_picture(state, pic).map(|img| img.size(size, size).radius(size / 5.))
            })
            .unwrap_or_else(|| initials(&w.look, &section.name, size)),
    }
}

/// The footer for `sticker`: a server's says which, with its picture, under
/// Favorites and Frequently Used too.
fn sticker_preview(w: &Window, meta: &StickerMeta) -> El {
    let state = w.client.state();
    let badge = meta
        .server_id
        .as_deref()
        .and_then(|sid| state.servers.iter().find(|known| known.id == sid))
        .and_then(|known| w.icon(known.icon.as_deref(), 32., 8.));
    let image = sticker_picture(state, &meta.sticker.picture);
    grid::preview(w, image, &meta.sticker.name, meta.origin.as_deref(), badge)
}

fn sticker_picture(state: &AppState, url: &str) -> Option<El> {
    pictures::image_as(state.pictures.get(url)?, pictures::Kind::Sticker)
}

/// A sticker's tile, whose picture moves while it's on screen.
fn sticker_tile(w: &Window, item: &StickerItem) -> El {
    let look = &w.look;
    let Sticker {
        id, name, picture, ..
    } = &item.sticker;
    let usable = item.usable;
    let send_id = id.clone();
    let fav_id = id.clone();
    let shown =
        w.client.state().pictures.get(picture).and_then(|shown| {
            pictures::image_in_list(shown, SurfaceFit::Fit, pictures::Kind::Sticker)
        });
    let preview = match shown {
        Some(img) => img.size(TILE, TILE).radius(6.0).label(name),
        // Its name stands in for a picture that can't be had, not for one on
        // its way.
        None if w.client.app.absent_pictures.contains(picture) => {
            placeholder_box(look, name, TILE, TILE)
        }
        None => el().size(TILE, TILE),
    };
    let mut click = col()
        .key(format!("picker/sticker/item/{id}"))
        .role("button")
        .label(name)
        .focusable(usable)
        .help(name)
        .size(TILE, TILE)
        .center()
        .radius(6.0)
        .hover(look.hover)
        .child(preview);
    if usable {
        click = click.on_press(move |w: &mut Window| {
            w.dispatch(Action::Picker(PickerAction::PickSticker(send_id.clone())));
            w.close_picker();
        });
    } else {
        click = click.child(super::locked(look).absolute(4., 4.));
    }
    col()
        .size(TILE, TILE)
        .hover_group()
        .on_hover_change(grid::describe(id.clone()))
        .child(click)
        .child(
            grid::favorite(
                look,
                format!("picker/sticker/star/{id}"),
                item.is_fav,
                move |w| {
                    w.dispatch(Action::Picker(PickerAction::FavoriteSticker(
                        fav_id.clone(),
                    )));
                },
            )
            .absolute(TILE - 18., 0.),
        )
}
