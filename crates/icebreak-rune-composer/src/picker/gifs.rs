//! GIFs tab inside the Expression Picker: search, Home (Favorites, Trending
//! GIFs, and category cards), Trending/Search/Favorites grids, and starring.

use crate::picker::WindowPicker;
use icebreak_app_state::{Action, AppState, GifView, PickerAction};
use icebreak_model::chat::GIF_CARD;
use icebreak_rune_kit::icons;
use icebreak_text::i18n::tr;
use rune::{Align, El, Tx, WakeKey, col, el, row, text, text_input};
use std::time::Duration;

use super::{
    gif_cache::{self, GifItem},
    gif_pic, grid,
    masonry::{self, BAND},
    playing, rows,
    width::tiles,
};
use icebreak_rune_kit::{
    look::{Look, rgb, type_},
    pictures::{self, Kind::Gif as GIF},
    widgets::{Kind, small_button},
    window::Window,
};

/// A term's card at the least it's drawn: it grows with the picker.
const WIDTH: f32 = 230.;
const HEIGHT: f32 = 110.;
/// How many of the results a card was rested on for load before the click.
const RESULTS_AHEAD: usize = 24;
/// How near the last band counts as near the end.
const END_BANDS: usize = 4;
/// How long the pointer rests on a term's card before it's searched for:
/// longer than for a room, as each is a search of Discord's.
const REST: Duration = Duration::from_millis(120);
const REST_WAKE: WakeKey = WakeKey::new(0x0067_6966_7201);

/// What the list shows, which another scroll position goes with.
pub(super) fn list_key(w: &Window) -> String {
    let gifs = &w.client.state().gifs;
    match gifs.view {
        GifView::Search => format!("picker/gif/search/{}", gifs.searched().unwrap_or_default()),
        view => format!("picker/gif/{view:?}"),
    }
}

/// The width the tab's content has.
pub(super) fn room(w: &Window) -> f32 {
    super::panel_width(w) - 26.
}

/// A card's sides in a picker as wide as it is now.
fn card_size(w: &Window) -> (f32, f32) {
    let (_, side) = tiles(room(w), WIDTH, 12.);
    (side, HEIGHT)
}

/// Pictures by address, each with the size to decode it at.
type Wanted = Vec<(String, u32, u32)>;

/// The pictures of the GIFs on screen and near it, with the size to decode
/// each at, and whether the list is near its end; once for each place the
/// list is at.
pub(super) fn near(w: &mut Window) -> Option<(Wanted, bool)> {
    let plan = gif_cache::get_or_build(w);
    let (columns, side) = masonry::columns(room(w));
    if !rows::to_ask(w, plan.stamp, columns) {
        return None;
    }
    let state = w.client.state();
    let gifs = &state.gifs;
    let mut wanted: Vec<(&str, (u32, u32))> = Vec::new();
    let mut near_end = false;
    if gifs.view == GifView::Home {
        let favorite = state.favorites_cover();
        let cards = favorite
            .into_iter()
            .map(|gif| gif.src.as_str())
            .chain(gifs.home());
        wanted.extend(cards.map(|src| (src, GIF_CARD)));
        let results = gifs.results.iter().take(RESULTS_AHEAD);
        wanted.extend(results.map(|gif| {
            let size = masonry::pixels((gif.width, gif.height), side);
            (gif.src.as_str(), size)
        }));
    } else {
        let (bands, shown) = (&plan.masonry.bands, &w.picker.rows);
        // A tall one in view may start in a band well above it.
        let on_screen = (!shown.is_empty()).then(|| {
            let (from, to) = (shown.start as f32 * BAND, shown.end as f32 * BAND);
            plan.masonry.between(from, to)
        });
        let around = rows::around(shown, bands.len()).flat_map(|band| bands[band].iter().copied());
        wanted.extend(on_screen.into_iter().flatten().chain(around).map(|index| {
            let item = &plan.items[index];
            (item.src.as_str(), masonry::pixels(item.size, side))
        }));
        near_end = shown.end + END_BANDS >= bands.len();
    }
    let mut seen = std::collections::HashSet::new();
    let wanted = wanted
        .into_iter()
        .filter(|(src, _)| !src.is_empty() && seen.insert(*src))
        .map(|(src, (width, height))| (src.to_owned(), width, height))
        .collect();
    Some((wanted, near_end))
}

/// The search whose card the pointer has rested on, once it's time to ask.
pub(super) fn rested(w: &mut Window, now: f64) -> Option<Option<String>> {
    let (query, _) = w.picker.resting.take_if(|(_, due)| now >= *due)?;
    Some(query)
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
        GifView::Home => home_view(look, state, card_size(w)),
        GifView::Trending | GifView::Search => results_view(w),
        GifView::Favorites => favorites_view(w),
    };
    (top, body)
}

fn home_view(look: &Look, state: &AppState, size: (f32, f32)) -> El {
    let gifs = &state.gifs;
    let mut grid = row().w_full().gap(12.0).flex_wrap();
    grid = grid.child(category_card(
        look,
        size,
        "picker/gif/favorites",
        tr("Favorites"),
        state
            .favorites_cover()
            .and_then(|fav| gif_pic(state, &fav.src)),
        |w| w.dispatch(Action::Picker(PickerAction::ShowGifs(GifView::Favorites))),
    ));
    let trending_pic = gifs
        .trending_preview
        .as_ref()
        .and_then(|g| gif_pic(state, &g.src));
    grid = grid.child(
        category_card(
            look,
            size,
            "picker/gif/trending",
            tr("Trending GIFs"),
            trending_pic,
            |w| w.dispatch(Action::Picker(PickerAction::ShowGifs(GifView::Trending))),
        )
        .on_hover_change(rest_on(None)),
    );
    for (idx, cat) in gifs.categories.iter().enumerate() {
        let name = cat.name.clone();
        let pic = gif_pic(state, &cat.src);
        grid = grid.child(
            category_card(
                look,
                size,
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
            )
            .on_hover_change(rest_on(Some(cat.name.clone()))),
        );
    }

    let mut content = col().w_full().gap(8.0).child(grid);
    if gifs.home_loading {
        content = content.child(text(tr("Loading…")).font(type_::SMALL).color(look.muted));
    }
    if let Some(err) = &gifs.home_error {
        content = content.child(icebreak_rune_kit::form::error(look, err));
    }
    content
}

fn results_view(w: &Window) -> El {
    let look = &w.look;
    let gifs = &w.client.state().gifs;
    let mut content = col().w_full().gap(8.0);
    let suggested = (!gifs.suggestions.is_empty()).then(|| {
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
        chips
    });
    if let Some(err) = &gifs.error {
        return content.child(icebreak_rune_kit::form::error(look, err));
    }
    if gifs.loading && gifs.results.is_empty() {
        return content.child(text(tr("Loading…")).font(type_::SMALL).color(look.muted));
    }
    if gif_cache::get_or_build(w).items.is_empty() {
        content = content.children(suggested).child(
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
    // Below the results, which they'd push down as they come.
    content.child(tiles_view(w)).children(suggested)
}

fn favorites_view(w: &Window) -> El {
    let (look, state) = (&w.look, w.client.state());
    if gif_cache::get_or_build(w).items.is_empty() {
        let none = state.favorite_gifs.is_some() && state.gifs.query.trim().is_empty();
        return text(if none {
            tr("Click the star in the corner of a GIF to favorite it. Favorites will show up here!")
        } else {
            tr("No favorite GIFs match your search.")
        })
        .font(type_::SMALL)
        .color(look.muted)
        .wrap();
    }
    tiles_view(w)
}

/// The GIFs listed, a band at a time.
fn tiles_view(w: &Window) -> El {
    let plan = gif_cache::get_or_build(w);
    col()
        .key("picker/gif/rows")
        .w_full()
        .growth(rune::GrowthSpec::default())
        .virtual_rows(
            plan.masonry.bands.len(),
            BAND,
            |_: &Window, index| format!("picker/gif/row/{index}").into(),
            move |w: &Window, index| {
                let top = index as f32 * BAND;
                let starting = plan.masonry.bands[index].iter();
                el().w_full().h(BAND).children(starting.map(|&at| {
                    let place = plan.masonry.places[at];
                    gif_tile(w, (place.width, place.height), at, &plan.items[at])
                        .absolute(place.x, place.y - top)
                }))
            },
        )
        // A tile is in the band it starts in, and the tallest reach almost a
        // view down from there; a fling goes a third of one in a frame.
        .virtual_overscan(1.5, 1.0)
        // What's in view is told by where the list is (`playing`), and a tile
        // holds its GIF's frames, so nothing is built again for a scroll.
        .on_visible_rows(|w: &mut Window, shown| {
            rows::scrolled(w, shown);
            false
        })
}

/// The pointer came onto the card of `query`, or left it.
fn rest_on(query: Option<String>) -> impl Fn(&mut Window, bool, &mut Tx) {
    move |w, over, tx| {
        if over {
            w.picker.resting = Some((query.clone(), tx.clock() + REST.as_secs_f64()));
            tx.wake_after_key(REST_WAKE, REST);
        } else {
            w.picker.resting.take_if(|(at, _)| *at == query);
        }
    }
}

fn category_card(
    look: &Look,
    (width, height): (f32, f32),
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
        .size(width, height)
        .center()
        .radius(4.0)
        .fill(look.raised)
        .hover(look.hover)
        .on_press(on_press);
    if let Some(img) = pic {
        tile = tile.child(img.size(width, height).radius(4.0).absolute(0.0, 0.0));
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

/// A GIF's tile, which moves while it's on screen.
fn gif_tile(w: &Window, (width, height): (f32, f32), idx: usize, item: &GifItem) -> El {
    let look = &w.look;
    let send_url = item.url.clone();
    let fav_url = item.url.clone();
    let picture = playing::picture(w, &item.src)
        .and_then(|picture| pictures::image_in_list(picture, rune::SurfaceFit::Fill, GIF));
    let preview = match picture {
        Some(img) => img.size(width, height).radius(6.0).label("GIF"),
        // On its way: one that can't be had isn't listed.
        None => el().size(width, height),
    };
    col()
        .key(format!("picker/gif/item/{idx}"))
        .size(width, height)
        .hover_group()
        .child(
            col()
                .role("button")
                .label(tr("Send GIF"))
                .focusable(true)
                .size(width, height)
                .radius(6.0)
                .on_press(move |w: &mut Window, tx: &mut Tx| {
                    w.dispatch(Action::Picker(PickerAction::PickGif {
                        url: send_url.clone(),
                        insert: tx.mods().shift,
                    }));
                    w.close_picker();
                })
                .child(preview),
        )
        .child(
            grid::favorite(
                look,
                format!("picker/gif/star/{idx}"),
                item.favorite,
                move |w| w.dispatch(Action::Picker(PickerAction::FavoriteGif(fav_url.clone()))),
            )
            // Only under the pointer, where there is one.
            .group_opacity(if w.touch() { 1.0 } else { 0.0 }, 1.0)
            .absolute(width - 24., 6.),
        )
}
