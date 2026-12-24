//! GIFs tab inside the Expression Picker: search, Home (Favorites, Trending
//! GIFs, and category cards), Trending/Search/Favorites grids, and starring.

use crate::picker::WindowPicker;
use icebreak_app_state::{Action, AppState, GifView, PickerAction};
use icebreak_rune_kit::icons;
use icebreak_text::i18n::tr;
use rune::{Align, El, col, row, text, text_input};

use super::{gif_pic, placeholder_box};
use icebreak_rune_kit::{
    look::{Look, rgb, type_},
    widgets::{Kind, small_button},
    window::Window,
};

const WIDTH: f32 = 230.;
const HEIGHT: f32 = 110.;
const TILE_W: f32 = 152.0;
const TILE_H: f32 = 104.0;

fn for_each_wanted(state: &AppState, limit: usize, mut f: impl FnMut(&str, u32, u32) -> bool) {
    let mut count = 0;
    let mut push = |src: &str, w: u32, h: u32| -> bool {
        if count >= limit {
            return false;
        }
        count += 1;
        f(src, w, h)
    };
    match state.gifs.view {
        GifView::Home => {
            if let Some(fav) = state.favorite_gifs.as_deref().and_then(|list| list.first())
                && !push(&fav.src, WIDTH as u32, HEIGHT as u32)
            {
                return;
            }
            if let Some(gif) = &state.gifs.trending_preview
                && !push(&gif.src, WIDTH as u32, HEIGHT as u32)
            {
                return;
            }
            for cat in &state.gifs.categories {
                if !push(&cat.src, WIDTH as u32, HEIGHT as u32) {
                    return;
                }
            }
        }
        GifView::Trending | GifView::Search => {
            for gif in state.gifs.results.iter().take(limit) {
                if !push(&gif.src, TILE_W as u32, TILE_H as u32) {
                    return;
                }
            }
        }
        GifView::Favorites => {
            for fav in state.shown_favorite_gifs().into_iter().take(limit) {
                if !push(&fav.src, TILE_W as u32, TILE_H as u32) {
                    return;
                }
            }
        }
    }
}

pub fn wanted_pictures(state: &AppState, limit: usize) -> Vec<(String, u32, u32)> {
    let mut out = Vec::new();
    for_each_wanted(state, limit, |src, w, h| {
        out.push((src.to_owned(), w, h));
        true
    });
    out
}

pub(super) fn matches_shown(
    state: &AppState,
    limit: usize,
    current: &[(String, u32, u32)],
) -> bool {
    let mut idx = 0;
    let mut same = true;
    for_each_wanted(state, limit, |src, w, h| match current.get(idx) {
        Some((cur_src, cur_w, cur_h)) if cur_src == src && *cur_w == w && *cur_h == h => {
            idx += 1;
            true
        }
        _ => {
            same = false;
            false
        }
    });
    same && idx == current.len()
}

pub fn view(w: &Window) -> (El, El) {
    let look = &w.look;
    let state = w.client.state();
    let gifs = &state.gifs;

    let placeholder = if gifs.view == GifView::Favorites {
        tr("Search Favorites")
    } else {
        tr("Search Klipy")
    };
    let mut top = row().w_full().gap(6.0).items_center();
    if gifs.view != GifView::Home {
        top = top.child(icons::icon_button(
            look,
            "picker/gif/back",
            &icons::ARROW_LEFT,
            tr("Back"),
            Kind::Plain,
            |w| {
                w.dispatch(Action::Picker(PickerAction::ShowGifs(GifView::Home)));
            },
        ));
    }
    top = top.child(super::search(
        w,
        text_input(&w.picker.gif_query, type_::ROW)
            .key("picker/gif/search")
            .label(placeholder)
            .placeholder(placeholder, look.faint)
            .align_y(Align::Center)
            .color(look.text)
            .on_edit(|w: &mut Window| &mut w.picker.gif_query),
    ));

    let body = match gifs.view {
        GifView::Home => home_view(look, state),
        GifView::Trending | GifView::Search => results_view(look, state),
        GifView::Favorites => favorites_view(look, state),
    };
    (top, body)
}

fn home_view(look: &Look, state: &AppState) -> El {
    let gifs = &state.gifs;
    let mut grid = row().w_full().gap(12.0).flex_wrap();
    grid = grid.child(category_card(
        look,
        "picker/gif/favorites",
        tr("Favorites"),
        state
            .favorite_gifs
            .as_deref()
            .and_then(|list| list.first())
            .and_then(|fav| gif_pic(state, &fav.src)),
        |w| w.dispatch(Action::Picker(PickerAction::ShowGifs(GifView::Favorites))),
    ));
    let trending_pic = gifs
        .trending_preview
        .as_ref()
        .and_then(|g| gif_pic(state, &g.src));
    grid = grid.child(category_card(
        look,
        "picker/gif/trending",
        tr("Trending GIFs"),
        trending_pic,
        |w| w.dispatch(Action::Picker(PickerAction::ShowGifs(GifView::Trending))),
    ));
    for (idx, cat) in gifs.categories.iter().enumerate() {
        let name = cat.name.clone();
        let pic = gif_pic(state, &cat.src);
        grid = grid.child(category_card(
            look,
            &format!("picker/gif/cat/{idx}"),
            &cat.name,
            pic,
            move |w| {
                w.picker.gif_query.replace_text(name.clone());
                w.picker.told_gif_query.clone_from(&name);
                w.dispatch(Action::Picker(PickerAction::SearchGifCategory(
                    name.clone(),
                )));
            },
        ));
    }

    let mut content = col().w_full().gap(8.0).child(grid);
    if gifs.home_loading {
        content = content.child(text(tr("Loading…")).font(type_::SMALL).color(look.muted));
    }
    if let Some(err) = &gifs.home_error {
        content = content.child(text(err.clone()).font(type_::SMALL).color(look.danger));
    }
    content
}

fn results_view(look: &Look, state: &AppState) -> El {
    let gifs = &state.gifs;
    let mut content = col().w_full().gap(8.0);
    if !gifs.suggestions.is_empty() {
        let mut chips = row().w_full().gap(6.0).flex_wrap();
        for (idx, term) in gifs.suggestions.iter().enumerate() {
            let term_owned = term.clone();
            chips = chips.child(small_button(
                look,
                format!("picker/gif/suggest/{idx}"),
                term.clone(),
                Kind::Plain,
                move |w| {
                    w.picker.gif_query.replace_text(term_owned.clone());
                    w.picker.told_gif_query.clone_from(&term_owned);
                    w.dispatch(Action::Picker(PickerAction::SearchGifs(term_owned.clone())));
                },
            ));
        }
        content = content.child(chips);
    }
    if let Some(err) = &gifs.error {
        return content.child(text(err.clone()).font(type_::SMALL).color(look.danger));
    }
    if gifs.loading && gifs.results.is_empty() {
        return content.child(text(tr("Loading…")).font(type_::SMALL).color(look.muted));
    }
    if gifs.results.is_empty() {
        content = content.child(
            text(tr("No GIFs match your search."))
                .font(type_::SMALL)
                .color(look.muted),
        );
        if !gifs.suggestions.is_empty() {
            content = content.child(
                text(tr(
                    "Your perfect GIF is in another castle. Try the suggested keywords below!",
                ))
                .font(type_::SMALL)
                .color(look.secondary)
                .wrap(),
            );
        }
        return content;
    }
    let mut grid = row().w_full().gap(8.0).flex_wrap();
    for (idx, gif) in gifs.results.iter().enumerate() {
        let is_fav = state.is_favorite_gif(&gif.url);
        let pic = gif_pic(state, &gif.src);
        grid = grid.child(gif_tile(look, idx, &gif.url, is_fav, pic));
    }
    content.child(grid)
}

fn favorites_view(look: &Look, state: &AppState) -> El {
    let favs = state.shown_favorite_gifs();
    if favs.is_empty() {
        let none = state
            .favorite_gifs
            .as_ref()
            .is_some_and(|all| all.is_empty());
        return text(if none {
            tr("Click the star in the corner of a GIF to favorite it. Favorites will show up here!")
        } else {
            tr("No favorite GIFs match your search.")
        })
        .font(type_::SMALL)
        .color(look.muted)
        .wrap();
    }
    let mut grid = row().w_full().gap(8.0).flex_wrap();
    for (idx, fav) in favs.into_iter().enumerate() {
        let pic = gif_pic(state, &fav.src);
        grid = grid.child(gif_tile(look, idx, &fav.url, true, pic));
    }
    grid
}

fn category_card(
    look: &Look,
    key: &str,
    label: &str,
    pic: Option<El>,
    on_press: impl Fn(&mut Window) + 'static,
) -> El {
    let mut tile = col()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .size(WIDTH, HEIGHT)
        .center()
        .radius(4.0)
        .fill(look.raised)
        .hover(look.hover)
        .on_press(on_press);
    if let Some(img) = pic {
        tile = tile.child(img.size(WIDTH, HEIGHT).radius(4.0).absolute(0.0, 0.0));
    }
    let mut overlay = row().w_full().h_full().radius(4.).center().gap(6.).px(8.);
    let white = rgb(0xffffff);
    overlay = match key {
        "picker/gif/favorites" => overlay.fill(look.accent.alpha(0.86)),
        "picker/gif/trending" => {
            overlay
                .fill(rgb(0).alpha(0.45))
                .child(icons::draw(&icons::TRENDING_UP, 18., white))
        }
        _ => overlay.fill(rgb(0).alpha(0.45)),
    };
    let font = rune::TextStyle::new(15.0, 600.0);
    tile.child(overlay.child(text(label).font(font).color(white).truncate()))
}

fn gif_tile(look: &Look, idx: usize, url: &str, is_fav: bool, pic: Option<El>) -> El {
    let send_url = url.to_owned();
    let fav_url = url.to_owned();
    let preview = match pic {
        Some(img) => img.size(TILE_W, TILE_H).radius(6.0).label("GIF"),
        None => placeholder_box(look, "GIF", TILE_W, TILE_H),
    };
    col()
        .key(format!("picker/gif/item/{idx}"))
        .w(TILE_W)
        .gap(2.0)
        .radius(8.0)
        .fill(look.raised)
        .child(
            col()
                .role("button")
                .label("Send GIF")
                .focusable(true)
                .hover(look.hover)
                .radius(6.0)
                .on_press(move |w: &mut Window, tx: &mut rune::Tx| {
                    w.dispatch(Action::Picker(PickerAction::PickGif {
                        url: send_url.clone(),
                        insert: tx.mods().shift,
                    }));
                    w.close_picker();
                })
                .child(preview),
        )
        .child(
            row().w_full().justify_end().px(4.0).pb(4.0).child(
                icons::icon_button(
                    look,
                    format!("picker/gif/star/{idx}"),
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
                    move |w| w.dispatch(Action::Picker(PickerAction::FavoriteGif(fav_url.clone()))),
                )
                .label(if is_fav {
                    tr("Remove from Favorites")
                } else {
                    tr("Add to Favorites")
                }),
            ),
        )
}
