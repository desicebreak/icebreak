//! Stickers tab inside the Expression Picker: search box, listed collections
//! (Frequently Used, Favorites, server stickers, default packs), locked
//! indicators for unavailable external stickers, and starring.

use super::grid::{self, Grid};
use crate::picker::WindowPicker;
use icebreak_app_account::prelude::*;
use icebreak_app_state::{Action, AppState, PickerAction, StickerPicture};
use icebreak_model::chat::Sticker;
use icebreak_text::i18n::tr;
use rune::{Align, Color, El, col, row, text, text_input};

use super::placeholder_box;
use icebreak_rune_kit::{
    icons,
    look::{Look, type_},
    pictures,
    widgets::initials,
    window::Window,
};

const TILE: f32 = 96.0;

pub fn wanted_pictures(state: &AppState, nitro: bool, limit: usize) -> Vec<String> {
    let mut out = Vec::new();
    for collection in state.stickers.listed(nitro) {
        for (sticker, _) in collection.stickers {
            if !sticker.picture.is_empty() && !out.contains(&sticker.picture) {
                out.push(sticker.picture.clone());
                if out.len() >= limit {
                    return out;
                }
            }
        }
    }
    out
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
    let collections = state.stickers.listed(nitro);
    let mut sections = col().w_full().grow(1.).min_h(0.);
    if let Some(err) = &state.stickers.error {
        sections = sections.child(text(err.clone()).font(type_::SMALL).color(look.danger));
    }
    if state.stickers.loading && collections.is_empty() {
        return (
            search,
            sections.child(text(tr("Loading…")).font(type_::SMALL).color(look.muted)),
        );
    }
    if collections.is_empty() {
        return (
            search,
            sections.child(
                text(tr("No stickers match your search."))
                    .font(type_::SMALL)
                    .color(look.muted),
            ),
        );
    }

    let mut groups = Grid::new(w);
    let mut preview = None;
    for collection in collections {
        let face = |size: f32, ink: Color| match collection.id {
            "favorites" => icons::draw(&icons::STAR_FILLED, size.min(grid::ICON), ink),
            "frequent" => icons::draw(&icons::CLOCK, size.min(grid::ICON), ink),
            _ => state
                .servers
                .iter()
                .find(|server| server.id == collection.id)
                .and_then(|server| w.icon(server.icon.as_deref(), size, size / 2.))
                .or_else(|| {
                    let (cover, _) = collection
                        .stickers
                        .iter()
                        .find(|(sticker, _)| sticker.id == collection.cover)
                        .or_else(|| collection.stickers.first())?;
                    sticker_picture(state, &cover.picture)
                        .map(|img| img.size(size, size).radius(size / 5.))
                })
                .unwrap_or_else(|| initials(look, collection.name, size)),
        };
        let mut grid = row().w_full().gap(12.).flex_wrap();
        for (sticker, usable) in &collection.stickers {
            let usable = *usable;
            let pic = sticker_picture(state, &sticker.picture);
            // The one pointed at, or the first until one is.
            let shows = match w.picker.hovered.as_deref() {
                Some(hovered) => hovered == sticker.id,
                None => preview.is_none(),
            };
            if shows {
                preview = Some(sticker_preview(w, sticker, collection.name, collection.id));
            }
            let is_fav = state.stickers.is_favorite_sticker(&sticker.id);
            // A little to spare beside each, so that columns are 111 apart
            // and rows 108.
            let tile = sticker_tile(look, &sticker.id, &sticker.name, usable, is_fav, pic);
            grid = grid.child(col().mr(3.).child(tile));
        }
        groups = groups.add(w, collection.name, face, grid);
    }
    (
        search,
        sections.child(groups.finish(w, tr("Click a sticker to send it."), preview)),
    )
}

/// The footer for `sticker`: a server's says which, with its picture, under
/// Favorites and Frequently Used too.
fn sticker_preview(w: &Window, sticker: &Sticker, collection: &str, id: &str) -> El {
    let state = w.client.state();
    let server = state
        .stickers
        .servers
        .iter()
        .find(|server| server.stickers.iter().any(|own| own.id == sticker.id));
    let origin = match server {
        Some(server) => Some(server.name.as_str()),
        None => (!matches!(id, "favorites" | "frequent")).then_some(collection),
    };
    let badge = server
        .and_then(|server| state.servers.iter().find(|known| known.id == server.id))
        .and_then(|known| w.icon(known.icon.as_deref(), 32., 8.));
    let image = sticker_picture(state, &sticker.picture);
    grid::preview(w, image, &sticker.name, origin, badge)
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
