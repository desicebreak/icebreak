//! Stickers tab inside the Expression Picker: search box, listed collections
//! (Frequently Used, Favorites, server stickers, default packs), locked
//! indicators for unavailable external stickers, and starring.

use std::{collections::HashSet, sync::Arc};

use icebreak_app_account::prelude::*;
use icebreak_app_state::{Action, AppState, PickerAction, StickerPicture};
use icebreak_rune_kit::{
    icons,
    look::{Look, type_},
    pictures,
    widgets::initials,
    window::Window,
};
use icebreak_text::i18n::tr;
use rune::{Align, Color, El, col, row, text, text_input};

use super::{
    WindowPicker,
    grid::{self, Grid},
    placeholder_box,
    sticker_cache::{self, StickerMeta, StickerSection},
};

const TILE: f32 = 96.0;
const ROW_H: f32 = 108.0;
const COL_STRIDE: f32 = 111.0;

pub fn wanted_pictures(state: &AppState, nitro: bool, limit: usize) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for collection in state.stickers.listed(nitro) {
        for (sticker, _) in collection.stickers {
            if !sticker.picture.is_empty() && seen.insert(sticker.picture.as_str()) {
                out.push(sticker.picture.clone());
                if out.len() >= limit {
                    return out;
                }
            }
        }
    }
    out
}

pub(super) fn matches_shown(
    state: &AppState,
    nitro: bool,
    limit: usize,
    current: &[String],
) -> bool {
    let mut seen = HashSet::new();
    let mut idx = 0;
    for collection in state.stickers.listed(nitro) {
        for (sticker, _) in collection.stickers {
            if !sticker.picture.is_empty() && seen.insert(sticker.picture.as_str()) {
                if current.get(idx).map(String::as_str) != Some(sticker.picture.as_str()) {
                    return false;
                }
                idx += 1;
                if idx >= limit {
                    return idx == current.len();
                }
            }
        }
    }
    idx == current.len()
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
        sections = sections.child(text(err.clone()).font(type_::SMALL).color(look.danger));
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

    let width = super::panel_width(w);
    let avail = (width - 2. - 48. - 16.).max(0.);
    let columns = ((avail + 12.) / COL_STRIDE).floor().max(1.) as usize;

    let mut groups = Grid::new(w);
    let mut starts = Vec::with_capacity(plan.sections.len());
    let mut count = 0usize;
    for section in &plan.sections {
        let face = section_face(w, section, grid::RAIL, groups.ink(w));
        groups = groups.shortcut(
            w,
            &section.name,
            face,
            format!("picker/sticker-row/{count}"),
        );
        starts.push(count);
        count += 1;
        if !grid::folded(w, &section.name) {
            count += section.items.len().div_ceil(columns);
        }
    }
    if count > 0 {
        let starts = Arc::new(starts);
        let row_starts = Arc::clone(&starts);
        let row_plan = Arc::clone(&plan);
        let body = col()
            .key("picker/sticker-rows")
            .w_full()
            .growth(rune::GrowthSpec::default())
            .virtual_rows(
                count,
                ROW_H,
                |_: &Window, index| format!("picker/sticker-row/{index}").into(),
                move |w: &Window, index| {
                    let nth = row_starts.partition_point(|&start| start <= index) - 1;
                    let start = row_starts[nth];
                    let section = &row_plan.sections[nth];
                    if start == index {
                        let face = section_face(w, section, grid::HEAD, w.look.text);
                        return row().w_full().child(grid::heading(w, &section.name, face));
                    }
                    let state = w.client.state();
                    let offset = (index - start - 1) * columns;
                    let mut line = row().w_full().h(ROW_H).gap(12.);
                    for item in section.items.iter().skip(offset).take(columns) {
                        let pic = sticker_picture(state, &item.sticker.picture);
                        let tile = sticker_tile(
                            &w.look,
                            &item.sticker.id,
                            &item.sticker.name,
                            item.usable,
                            item.is_fav,
                            pic,
                        );
                        line = line.child(col().mr(3.).child(tile));
                    }
                    line
                },
            )
            .on_visible_rows(move |w: &mut Window, range| {
                let nth = starts.partition_point(|&start| start <= range.start);
                let section = (!range.is_empty()).then(|| nth.saturating_sub(1));
                let changed = w.picker.row_section != section;
                w.picker.row_section = section;
                changed
            });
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
    match state.stickers.pictures.get(url) {
        Some(StickerPicture::Shown(picture)) => {
            pictures::image_as(picture, pictures::Kind::Sticker)
        }
        _ => None,
    }
}

fn sticker_tile(
    look: &Look,
    id: &str,
    name: &str,
    usable: bool,
    is_fav: bool,
    pic: Option<El>,
) -> El {
    let send_id = id.to_owned();
    let fav_id = id.to_owned();
    let label = if usable {
        name.to_owned()
    } else {
        format!("🔒 {name}")
    };
    let preview = match pic {
        Some(img) => img.size(TILE, TILE).radius(6.0).label(name),
        None => placeholder_box(look, &label, TILE, TILE),
    };
    let mut click = col()
        .key(format!("picker/sticker/item/{id}"))
        .role("button")
        .label(name)
        .focusable(usable)
        .help(&label)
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
        click = click.child(text("🔒").absolute(4., 4.));
    }
    col()
        .size(TILE, TILE)
        .hover_group()
        .on_hover_change(grid::describe(id.to_owned()))
        .child(click)
        .child(
            grid::favorite(
                look,
                format!("picker/sticker/star/{id}"),
                is_fav,
                move |w| {
                    w.dispatch(Action::Picker(PickerAction::FavoriteSticker(
                        fav_id.clone(),
                    )));
                },
            )
            .absolute(TILE - 18., 0.),
        )
}
