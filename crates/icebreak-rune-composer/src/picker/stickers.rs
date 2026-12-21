//! Stickers tab inside the Expression Picker: search box, listed collections
//! (Frequently Used, Favorites, server stickers, default packs), locked
//! indicators for unavailable external stickers, and starring.

use crate::picker::WindowPicker;
use icebreak_app_account::prelude::*;
use icebreak_app_state::{Action, AppState, PickerAction, StickerPicture};
use icebreak_rune_kit::icons;
use icebreak_text::i18n::tr;
use rune::{Align, El, col, row, text, text_input};

use super::placeholder_box;
use icebreak_rune_kit::{
    look::{Look, type_},
    pictures,
    widgets::Kind,
    window::Window,
};

const TILE: f32 = 88.0;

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
    let search = text_input(&w.picker.sticker_query, type_::ROW)
        .key("picker/sticker/search")
        .label(tr("Find the perfect sticker"))
        .placeholder(tr("Find the perfect sticker"), look.faint)
        .align_y(Align::Center)
        .color(look.text)
        .w_full()
        .h(34.0)
        .px(10.0)
        .radius(6.0)
        .fill(look.field)
        .on_edit(|w: &mut Window| &mut w.picker.sticker_query);

    let nitro = w.client.app.discord_nitro();
    let collections = state.stickers.listed(nitro);
    let mut sections = col().w_full().gap(12.0);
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

    for collection in collections {
        let mut grid = row().w_full().gap(8.0).flex_wrap();
        for (sticker, usable) in collection.stickers {
            let pic = match state.stickers.pictures.get(&sticker.picture) {
                Some(StickerPicture::Shown(picture)) => {
                    pictures::image_as(picture, pictures::Kind::Sticker)
                }
                _ => None,
            };
            let is_fav = state.stickers.is_favorite_sticker(&sticker.id);
            grid = grid.child(sticker_tile(
                look,
                &sticker.id,
                &sticker.name,
                usable,
                is_fav,
                pic,
            ));
        }
        sections = sections.child(
            col()
                .w_full()
                .gap(6.0)
                .child(
                    text(collection.name.to_owned())
                        .font(type_::HEADING)
                        .color(look.muted),
                )
                .child(grid),
        );
    }

    sections = sections.child(
        text(tr("Click a sticker to send it."))
            .font(type_::SMALL)
            .color(look.muted),
    );
    (search, sections)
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
        Some(img) => img.size(TILE - 12.0, TILE - 12.0).radius(6.0).label(name),
        None => placeholder_box(look, &label, TILE - 12.0, TILE - 12.0),
    };
    let mut click = col()
        .key(format!("picker/sticker/item/{id}"))
        .role("button")
        .label(name)
        .focusable(true)
        .items_center()
        .padding(4.0)
        .radius(6.0)
        .hover(look.hover)
        .child(preview);
    if usable {
        click = click.on_press(move |w: &mut Window| {
            w.dispatch(Action::Picker(PickerAction::PickSticker(send_id.clone())));
            w.close_picker();
        });
    }
    col()
        .w(TILE)
        .radius(8.0)
        .fill(look.raised)
        .child(click)
        .child(
            row()
                .w_full()
                .px(4.0)
                .pb(4.0)
                .items_center()
                .child(
                    text(name.to_owned())
                        .font(type_::SMALL)
                        .color(if usable { look.text } else { look.muted })
                        .grow(1.0)
                        .truncate(),
                )
                .child(
                    icons::icon_button(
                        look,
                        format!("picker/sticker/star/{id}"),
                        if is_fav {
                            &icons::STAR_FILLED
                        } else {
                            &icons::STAR
                        },
                        if is_fav {
                            tr("Remove from Favorites")
                        } else {
                            tr("Add to Favorites")
                        },
                        Kind::Plain,
                        move |w| {
                            w.dispatch(Action::Picker(PickerAction::FavoriteSticker(
                                fav_id.clone(),
                            )));
                        },
                    )
                    .label(if is_fav {
                        tr("Remove from Favorites")
                    } else {
                        tr("Add to Favorites")
                    }),
                ),
        )
}
