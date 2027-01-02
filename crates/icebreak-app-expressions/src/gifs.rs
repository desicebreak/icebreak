//! The GIF picker, as Discord's client has it beside the emoji: a home of
//! trending terms, a search, the trending GIFs and the account's favourites.
//! A click sends a GIF's page as a message; Shift puts it in the composer.
//! The favourites' pictures and the home's are held from the start, all of
//! them, so that none is seen loading; a phone, and a search's results, keep
//! only those on screen or about to be, and none once the picker closes. A
//! picture whose tile grows is fetched again larger, the smaller one showing
//! until it comes.

use crate::prelude::*;
use crate::*;
use icebreak_model::chat::{FavoriteGif, GIF_CARD, GIF_TILE, Gif, GifCategory, HOLDS_EXPRESSIONS};
use icebreak_protocol::chat::SendOptions;
use std::{collections::hash_map::Entry, sync::atomic::Ordering};

#[doc(hidden)]
pub trait GifsActions {
    fn open_gifs(&mut self) -> Vec<Effect>;
    /// Asks for the favourite GIFs and the picker's home once, at a start, so
    /// their pictures are fetched ahead before the picker is ever opened.
    /// Opening the picker finds both answered, or tries again if one failed.
    fn prefetch_gifs(&mut self) -> Vec<Effect>;
    /// Asks for the favourites once, as opening the picker or pointing at a
    /// GIF's star does first.
    fn load_favorite_gifs(&mut self) -> Vec<Effect>;
    /// Closes the picker, letting go of the pictures it doesn't hold.
    fn close_gifs(&mut self) -> Vec<Effect>;
    /// The search field changed, after a pause in typing: search for it,
    /// or in Favorites filter them.
    fn search_gifs(&mut self, query: String) -> Vec<Effect>;
    /// Shows one of the picker's views; the home empties the search.
    fn show_gifs(&mut self, view: GifView) -> Vec<Effect>;
    /// A trending term's tile: search for it at once.
    fn search_gif_category(&mut self, name: String) -> Vec<Effect>;
    /// Searches for `query`, or asks for those trending, before the click
    /// its card is about to get.
    fn gifs_ahead(&mut self, query: Option<String>) -> Vec<Effect>;
    /// The pictures of the GIFs on screen or about to be, each with the size
    /// to decode it at; the rest are let go. `near_end` says the list is
    /// scrolled near its end, where a search suggests other terms.
    fn gifs_shown(&mut self, shown: Vec<(String, u32, u32)>, near_end: bool) -> Vec<Effect>;
    /// A GIF clicked, by its page: sends it as a message on its own, keeping
    /// a reply, or with `insert` puts it in the composer. The picker closes.
    fn pick_gif(&mut self, url: String, insert: bool) -> Vec<Effect>;
    /// Adds a GIF in the picker to the favourites, by its page, or takes
    /// it out.
    fn favorite_gif(&mut self, url: String) -> Vec<Effect>;
    /// The same for a message's GIF, by item and attachment.
    fn favorite_message_gif(&mut self, item: String, index: usize) -> Vec<Effect>;
    fn gif_categories_came(&mut self, result: Result<(Vec<GifCategory>, Option<Gif>), String>);
    fn gifs_came(&mut self, query: Option<String>, result: Result<Vec<Gif>, String>);
    fn gif_suggestions_came(&mut self, query: String, terms: Vec<String>);
    fn favorite_gifs_came(&mut self, result: Result<Vec<FavoriteGif>, String>) -> Vec<Effect>;
    /// Holds the favourites' pictures again, if they were let go of while
    /// memory was short.
    fn hold_favorite_gifs(&mut self) -> Vec<Effect>;
    /// Shows the favourites kept on disk, with the stars used since, until
    /// Discord's come.
    fn kept_favorite_gifs_came(&mut self, favorites: Vec<FavoriteGif>);
    fn gif_picture_came(&mut self, url: String, picture: Option<Arc<Picture>>);
}

trait GifsHelpers {
    fn ask_gifs(&mut self, query: Option<String>) -> Vec<Effect>;
    /// Adds a GIF to the favourites or takes it out, keeping them all on
    /// Discord; before Discord's have come, once they do.
    fn star_gif(&mut self, gif: Gif) -> Vec<Effect>;
    /// Fetches ahead every GIF of Discord's list of favourites, the first the
    /// picker shows first, on Discord's worker, keeping the cache to the list
    /// as it does. The files go to the disk, and the picker holds each one's
    /// first frame, but on a phone. The list kept on disk may be out of date,
    /// so it doesn't ask.
    fn prefetch_favorites(&mut self) -> Option<Effect>;
    /// Lets go of the pictures but those of `near`, and of the favourites and
    /// the home where they're held, and calls off those still loading.
    fn let_go_of_gifs(&mut self, near: &HashSet<&str>);
}

impl GifsActions for Application {
    fn open_gifs(&mut self) -> Vec<Effect> {
        if !self.state.can_pick_gifs() {
            return vec![];
        }
        // A plugin may have the tab open on the favourites.
        #[cfg(feature = "plugins")]
        if self.tap_plugin_picker().gifs_favourites == Some(true)
            && !self.state.gifs.open
            && self.state.gifs.query.is_empty()
        {
            self.state.gifs.view = GifView::Favorites;
        }
        let picker = &mut self.state.gifs;
        if !std::mem::replace(&mut picker.open, true) {
            picker.try_failed_again();
        }
        let mut effects = vec![];
        if picker.categories.is_empty() && !picker.home_loading {
            picker.home_loading = true;
            picker.home_error = None;
            effects.push(Effect::Backend(Command::Expressions(
                ExpressionCommand::GifCategories,
            )));
        }
        // A search that failed tries again.
        if picker.error.is_some()
            && let Some(asked) = picker.results_for.clone()
        {
            effects.extend(self.ask_gifs(asked));
        }
        effects.extend(self.load_favorite_gifs());
        effects.extend(self.hold_favorite_gifs());
        effects
    }

    fn hold_favorite_gifs(&mut self) -> Vec<Effect> {
        let gifs = &self.state.gifs;
        if HOLDS_EXPRESSIONS && gifs.favorites_fresh && !gifs.held {
            self.prefetch_favorites().into_iter().collect()
        } else {
            vec![]
        }
    }

    fn prefetch_gifs(&mut self) -> Vec<Effect> {
        if self.state.preview || std::mem::replace(&mut self.state.gifs.prefetched, true) {
            return vec![];
        }
        // The home's answer first: it is one small request, and its terms' pictures
        // are what the home draws. The favourites' list is the larger call, and
        // the GIFs it leads to take the longest to fetch, so it follows.
        let mut effects = vec![];
        if self.state.gifs.categories.is_empty() && !self.state.gifs.home_loading {
            self.state.gifs.home_loading = true;
            effects.push(Effect::Backend(Command::Expressions(
                ExpressionCommand::GifCategories,
            )));
        }
        effects.extend(self.load_favorite_gifs());
        effects
    }

    fn load_favorite_gifs(&mut self) -> Vec<Effect> {
        if self.state.gifs.favorites_fresh || self.state.gifs.favorites_asked || self.state.preview
        {
            return vec![];
        }
        self.state.gifs.favorites_asked = true;
        vec![Effect::Backend(Command::Expressions(
            ExpressionCommand::FavoriteGifs,
        ))]
    }

    fn close_gifs(&mut self) -> Vec<Effect> {
        self.state.gifs.open = false;
        self.let_go_of_gifs(&HashSet::new());
        vec![]
    }

    fn search_gifs(&mut self, query: String) -> Vec<Effect> {
        let picker = &mut self.state.gifs;
        picker.query.clone_from(&query);
        if picker.view == GifView::Favorites {
            return vec![];
        }
        let query = query.trim().to_owned();
        if query.is_empty() {
            picker.view = GifView::Home;
            return vec![];
        }
        picker.view = GifView::Search;
        if picker.searched() == Some(query.as_str()) && picker.error.is_none() {
            return vec![];
        }
        self.ask_gifs(Some(query))
    }

    fn show_gifs(&mut self, view: GifView) -> Vec<Effect> {
        let picker = &mut self.state.gifs;
        picker.view = view;
        match view {
            GifView::Home | GifView::Favorites => {
                picker.query.clear();
                vec![]
            }
            GifView::Trending => {
                picker.query.clear();
                if picker.results_for == Some(None) && picker.error.is_none() {
                    vec![]
                } else {
                    self.ask_gifs(None)
                }
            }
            GifView::Search => vec![],
        }
    }

    fn search_gif_category(&mut self, name: String) -> Vec<Effect> {
        let picker = &mut self.state.gifs;
        picker.view = GifView::Search;
        picker.query.clone_from(&name);
        if picker.searched() == Some(name.as_str()) && picker.error.is_none() {
            return vec![];
        }
        self.ask_gifs(Some(name))
    }

    fn gifs_ahead(&mut self, query: Option<String>) -> Vec<Effect> {
        let picker = &self.state.gifs;
        // Its results take the place of the last search's, which only the
        // home doesn't show.
        if !picker.open
            || picker.view != GifView::Home
            || (picker.results_for.as_ref() == Some(&query) && picker.error.is_none())
        {
            return vec![];
        }
        self.ask_gifs(query)
    }

    fn gifs_shown(&mut self, shown: Vec<(String, u32, u32)>, near_end: bool) -> Vec<Effect> {
        if !self.state.gifs.open {
            return vec![];
        }
        self.let_go_of_gifs(&shown.iter().map(|(url, _, _)| url.as_str()).collect());
        let picker = &mut self.state.gifs;
        let favorites: HashSet<&str> = self
            .state
            .favorite_gifs
            .iter()
            .flatten()
            .map(|favorite| favorite.src.as_str())
            .collect();
        let mut effects = vec![];
        picker.shown += 1;
        // The nearest come first in the list, and each list before the last.
        let urgencies = (0..(picker.shown + 1) << 16).rev();
        for ((url, width, height), urgency) in shown.into_iter().zip(urgencies) {
            if url.is_empty() {
                continue;
            }
            let asked = match picker.pictures.entry(url.clone()) {
                Entry::Occupied(asked) => {
                    let asked = asked.into_mut();
                    asked.urgency.store(urgency, Ordering::Relaxed);
                    if !asked.outgrown(width, height) {
                        continue;
                    }
                    asked
                }
                Entry::Vacant(new) => new.insert(AskedPicture::loading(urgency)),
            };
            let cancelled = asked.ask((width, height));
            let urgency = asked.urgency.clone();
            let favorite = favorites.contains(url.as_str());
            effects.push(Effect::Backend(Command::Expressions(
                ExpressionCommand::GifPicture {
                    url,
                    width,
                    height,
                    favorite,
                    urgency,
                    cancelled,
                },
            )));
        }
        if near_end
            && picker.view == GifView::Search
            && !picker.loading
            && let Some(query) = picker.searched().map(str::to_owned)
            && picker.suggested.as_deref() != Some(query.as_str())
        {
            picker.suggested = Some(query.clone());
            effects.push(Effect::Backend(Command::Expressions(
                ExpressionCommand::GifSuggestions(query),
            )));
        }
        effects
    }

    fn pick_gif(&mut self, url: String, insert: bool) -> Vec<Effect> {
        let Some(room) = self.state.selected.clone() else {
            return vec![];
        };
        if !self.state.can_pick_gifs() {
            return vec![];
        }
        let picked = self
            .state
            .gifs
            .results
            .iter()
            .find(|gif| gif.url == url)
            .and_then(|gif| gif.id.clone());
        let query = (self.state.gifs.view == GifView::Search)
            .then(|| self.state.gifs.searched().map(str::to_owned))
            .flatten();
        let mut effects = self.close_gifs();
        // A plugin may have a pick go into the composer, as Shift does.
        #[cfg(feature = "plugins")]
        let insert = insert || self.tap_plugin_picker().gif_insert == Some(true);
        #[cfg(feature = "plugins")]
        self.tap_plugins_picked(
            "gif",
            picked.as_deref().unwrap_or_default(),
            "",
            Some(&url),
            insert,
        );
        if insert {
            let draft = self.state.draft();
            let space = if draft.is_empty() || draft.ends_with(' ') {
                ""
            } else {
                " "
            };
            let body = format!("{draft}{space}{url}");
            effects.extend(self.set_draft(body));
            return effects;
        }
        let (reply, quiet_reply) = match self.state.compose.get(&room) {
            Some(Compose::Reply { item, ping, .. }) => (Some(item.clone()), !ping),
            _ => (None, false),
        };
        let options = SendOptions {
            quiet_reply,
            silent: false,
        };
        effects.extend(self.jump_to_present());
        effects.push(Effect::Backend(Command::Room(RoomCommand::Send {
            room,
            body: url,
            reply,
            options,
            files: vec![],
        })));
        if let (Some(id), Some(query)) = (picked, query) {
            effects.push(Effect::Backend(Command::Expressions(
                ExpressionCommand::GifPicked { id, query },
            )));
        }
        effects
    }

    fn favorite_gif(&mut self, url: String) -> Vec<Effect> {
        let gif = self
            .state
            .gifs
            .results
            .iter()
            .find(|gif| gif.url == url)
            .cloned()
            .unwrap_or(Gif {
                url,
                ..Default::default()
            });
        self.star_gif(gif)
    }

    fn favorite_message_gif(&mut self, item: String, index: usize) -> Vec<Effect> {
        let Some(gif) = self
            .state
            .message(&item)
            .and_then(|message| message.attachments.get(index))
            .and_then(|attachment| attachment.gif.clone())
        else {
            return vec![];
        };
        self.star_gif(gif)
    }

    fn gif_categories_came(&mut self, result: Result<(Vec<GifCategory>, Option<Gif>), String>) {
        let picker = &mut self.state.gifs;
        picker.home_loading = false;
        match result {
            Ok((categories, preview)) => {
                picker.categories = categories;
                picker.trending_preview = preview;
            }
            Err(error) => picker.home_error = Some(error),
        }
    }

    fn gifs_came(&mut self, query: Option<String>, result: Result<Vec<Gif>, String>) {
        let picker = &mut self.state.gifs;
        if picker.results_for.as_ref() != Some(&query) {
            return;
        }
        picker.loading = false;
        match result {
            Ok(gifs) => picker.results = gifs,
            Err(error) => picker.error = Some(error),
        }
    }

    fn gif_suggestions_came(&mut self, query: String, terms: Vec<String>) {
        let picker = &mut self.state.gifs;
        if picker.searched() == Some(query.as_str()) {
            picker.suggestions = terms;
        }
    }

    fn favorite_gifs_came(&mut self, result: Result<Vec<FavoriteGif>, String>) -> Vec<Effect> {
        self.state.gifs.favorites_asked = false;
        match result {
            Ok(mut favorites) => {
                let picker = &mut self.state.gifs;
                // READY and the settings request can both deliver the same list.
                // A disk snapshot still needs its first authoritative warmup.
                let already_fresh = picker.favorites_fresh;
                picker.favorites_fresh = true;
                let mut starred = false;
                for (gif, add) in std::mem::take(&mut picker.starred) {
                    starred |= star(&mut favorites, &gif, add);
                }
                if already_fresh
                    && !starred
                    && self.state.favorite_gifs.as_ref() == Some(&favorites)
                {
                    return Vec::new();
                }
                self.state.favorite_gifs = Some(favorites);
                self.state.favorite_gifs_changed += 1;
                let mut effects: Vec<Effect> = self.prefetch_favorites().into_iter().collect();
                if starred {
                    let favorites = self.state.favorite_gifs.clone().unwrap_or_default();
                    effects.push(Effect::Backend(Command::Expressions(
                        ExpressionCommand::SetFavoriteGifs(favorites),
                    )));
                }
                effects
            }
            // The stars used meanwhile wait for the next try.
            Err(error) => {
                tracing::warn!(%error, "could not load the favourite GIFs");
                vec![]
            }
        }
    }

    fn kept_favorite_gifs_came(&mut self, mut favorites: Vec<FavoriteGif>) {
        let picker = &self.state.gifs;
        if picker.favorites_fresh {
            return;
        }
        for (gif, add) in &picker.starred {
            star(&mut favorites, gif, *add);
        }
        self.state.favorite_gifs = Some(favorites);
        self.state.favorite_gifs_changed += 1;
    }

    fn gif_picture_came(&mut self, url: String, picture: Option<Arc<Picture>>) {
        self.state.gifs.picture_ended(&url, picture.is_some());
        let Some(asked) = self.state.gifs.pictures.get_mut(&url) else {
            // One to hold, which no tile asked for.
            if let Some(picture) = picture.filter(|_| HOLDS_EXPRESSIONS) {
                let favorites = self.state.favorite_gifs.iter().flatten();
                let size = if favorites.into_iter().any(|gif| gif.src == url) {
                    GIF_TILE
                } else if self.state.gifs.home().any(|src| src == url) {
                    GIF_CARD
                } else {
                    return;
                };
                let held = AskedPicture::held(picture, size);
                self.state.gifs.pictures.insert(url, held);
            }
            return;
        };
        match (picture, &asked.picture) {
            // A larger picture that didn't come, or one no larger than that
            // shown, as an earlier ask's coming late, leaves it.
            (None, GifPicture::Shown(_)) => {}
            (Some(picture), GifPicture::Shown(shown)) if picture.width <= shown.width => {}
            (picture, _) => {
                asked.picture = picture.map_or(GifPicture::Failed, GifPicture::Shown);
            }
        }
    }
}

impl GifsHelpers for Application {
    fn ask_gifs(&mut self, query: Option<String>) -> Vec<Effect> {
        let picker = &mut self.state.gifs;
        picker.results.clear();
        picker.results_for = Some(query.clone());
        picker.loading = true;
        picker.error = None;
        picker.suggestions.clear();
        picker.suggested = None;
        vec![Effect::Backend(Command::Expressions(
            ExpressionCommand::Gifs(query),
        ))]
    }

    fn star_gif(&mut self, gif: Gif) -> Vec<Effect> {
        let add = !self.state.is_favorite_gif(&gif.url);
        if add && gif.src.is_empty() {
            return vec![];
        }
        if let Some(favorites) = &mut self.state.favorite_gifs
            && star(favorites, &gif, add)
        {
            self.state.favorite_gifs_changed += 1;
        }
        if !self.state.gifs.favorites_fresh {
            self.state.gifs.starred.push((gif, add));
            return self.load_favorite_gifs();
        }
        let favorites = self.state.favorite_gifs.clone().unwrap_or_default();
        let mut effects = vec![Effect::Backend(Command::Expressions(
            ExpressionCommand::SetFavoriteGifs(favorites),
        ))];
        // A new favourite is kept as the rest are, not from the next start.
        if add {
            effects.extend(self.prefetch_favorites());
        }
        effects
    }

    fn prefetch_favorites(&mut self) -> Option<Effect> {
        self.state.gifs.held = true;
        let mut favorites: Vec<&FavoriteGif> = self.state.favorite_gifs.as_ref()?.iter().collect();
        favorites.sort_by_key(|favorite| std::cmp::Reverse(favorite.order));
        let mut seen = HashSet::new();
        let urls: Vec<String> = favorites
            .into_iter()
            .filter(|favorite| !favorite.src.is_empty() && seen.insert(favorite.src.as_str()))
            .map(|favorite| favorite.src.clone())
            .collect();
        let pictures = &self.state.gifs.pictures;
        let decode = urls
            .iter()
            .filter(|_| HOLDS_EXPRESSIONS)
            .filter(|url| !pictures.get(*url).is_some_and(AskedPicture::shown))
            .cloned()
            .collect();
        Some(Effect::Backend(Command::Expressions(
            ExpressionCommand::PrefetchFavorites { urls, decode },
        )))
    }

    fn let_go_of_gifs(&mut self, near: &HashSet<&str>) {
        let picker = &mut self.state.gifs;
        let mut pictures = std::mem::take(&mut picker.pictures);
        let held: HashSet<&str> = self
            .state
            .favorite_gifs
            .iter()
            .flatten()
            .map(|favorite| favorite.src.as_str())
            .chain(picker.home())
            .filter(|_| HOLDS_EXPRESSIONS)
            .collect();
        pictures.retain(|url, asked| {
            let keep =
                near.contains(url.as_str()) || (asked.shown() && held.contains(url.as_str()));
            if !keep {
                asked.cancel.send_replace(true);
            }
            keep
        });
        self.state.gifs.pictures = pictures;
    }
}

/// Adds `gif` to `favorites`, or takes it out; whether that changed them.
fn star(favorites: &mut Vec<FavoriteGif>, gif: &Gif, add: bool) -> bool {
    match (
        favorites
            .iter()
            .position(|favorite| favorite.url == gif.url),
        add,
    ) {
        (None, true) => {
            let added = FavoriteGif::of(gif, favorites);
            favorites.push(added);
            true
        }
        (Some(at), false) => {
            favorites.remove(at);
            true
        }
        _ => false,
    }
}
