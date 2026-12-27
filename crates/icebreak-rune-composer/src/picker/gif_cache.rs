//! What the GIFs tab lists, kept between frames: an account's thousand
//! favourites are filtered and sorted once for each change to them or to the
//! search, not for every frame.

use std::{cell::RefCell, hash::BuildHasher, sync::Arc};

use icebreak_app_state::GifView;
use icebreak_rune_kit::window::Window;

use super::rows;

pub(super) struct GifItem {
    /// Its page, which a message holds.
    pub url: String,
    pub src: String,
    pub favorite: bool,
}

pub(super) struct GifPlan {
    pub stamp: u64,
    /// The favourites the search leaves, or the results; none on the home.
    pub items: Vec<GifItem>,
}

#[derive(PartialEq, Eq)]
struct CacheKey {
    window_ptr: usize,
    view: GifView,
    /// What filters the favourites.
    query: String,
    favorites: (u32, Option<usize>),
    /// The home's pictures, or the results.
    listed: u64,
    /// Which GIFs have no picture to show.
    hidden: u32,
}

thread_local! {
    static GIF_CACHE: RefCell<Option<(CacheKey, Arc<GifPlan>)>> = const { RefCell::new(None) };
}

pub(super) fn clear() {
    GIF_CACHE.with(|cache| *cache.borrow_mut() = None);
}

fn build_key(w: &Window) -> CacheKey {
    let state = w.client.state();
    let gifs = &state.gifs;
    let hash = std::hash::BuildHasherDefault::<std::hash::DefaultHasher>::default();
    CacheKey {
        window_ptr: w as *const Window as usize,
        view: gifs.view,
        query: match gifs.view {
            GifView::Favorites => gifs.query.clone(),
            _ => String::new(),
        },
        favorites: (
            state.favorite_gifs_changed,
            state.favorite_gifs.as_ref().map(Vec::len),
        ),
        hidden: gifs.hidden_changed,
        listed: match gifs.view {
            GifView::Favorites => 0,
            GifView::Home => hash.hash_one((
                gifs.home().collect::<Vec<_>>(),
                gifs.results.iter().map(|gif| &gif.src).collect::<Vec<_>>(),
            )),
            GifView::Trending | GifView::Search => hash.hash_one(
                gifs.results
                    .iter()
                    .map(|gif| (&gif.url, &gif.src))
                    .collect::<Vec<_>>(),
            ),
        },
    }
}

pub(super) fn get_or_build(w: &Window) -> Arc<GifPlan> {
    let key = build_key(w);
    if let Some(plan) = GIF_CACHE.with(|cache| {
        cache
            .borrow()
            .as_ref()
            .filter(|(kept, _)| *kept == key)
            .map(|(_, plan)| Arc::clone(plan))
    }) {
        return plan;
    }
    let state = w.client.state();
    let items = match state.gifs.view {
        GifView::Home => Vec::new(),
        GifView::Favorites => state
            .shown_favorite_gifs()
            .into_iter()
            .map(|favorite| GifItem {
                url: favorite.url.clone(),
                src: favorite.src.clone(),
                favorite: true,
            })
            .collect(),
        GifView::Trending | GifView::Search => state
            .gifs
            .results
            .iter()
            .filter(|gif| !state.gifs.hides(&gif.src))
            .map(|gif| GifItem {
                url: gif.url.clone(),
                src: gif.src.clone(),
                favorite: state.is_favorite_gif(&gif.url),
            })
            .collect(),
    };
    let plan = Arc::new(GifPlan {
        stamp: rows::stamp(),
        items,
    });
    GIF_CACHE.with(|cache| *cache.borrow_mut() = Some((key, Arc::clone(&plan))));
    plan
}
