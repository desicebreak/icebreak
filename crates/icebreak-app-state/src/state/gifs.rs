//! The GIF picker, as Discord's client has it beside the emoji: a home of
//! (the behaviour is in the expressions area; this file holds the types)

use std::{collections::HashSet, sync::atomic::AtomicU64};

use super::*;
use icebreak_model::chat::{FavoriteGif, Gif, GifCategory};

/// What the picker shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GifView {
    /// The Favorites tile, "Trending GIFs" and the trending terms.
    #[default]
    Home,
    Trending,
    Favorites,
    /// What the search field finds.
    Search,
}

/// A picture the picker shows, by its address.
#[derive(Clone, Debug)]
pub enum GifPicture {
    Loading,
    Shown(Arc<Picture>),
    Failed,
}

/// A picture the picker shows, and the size it was last asked for at.
#[derive(Clone, Debug)]
pub struct AskedPicture {
    pub picture: GifPicture,
    pub size: (u32, u32),
    /// The higher the sooner it's loaded: what's on screen now before what a
    /// scroll has left or may bring.
    pub urgency: Arc<AtomicU64>,
    pub cancel: tokio::sync::watch::Sender<bool>,
}

impl AskedPicture {
    /// One that came without a tile asking.
    pub fn held(picture: Arc<Picture>, size: (u32, u32)) -> Self {
        Self {
            picture: GifPicture::Shown(picture),
            size,
            urgency: Arc::default(),
            cancel: tokio::sync::watch::channel(false).0,
        }
    }

    /// One to load, as soon as `urgency` has it, once it's [asked](Self::ask)
    /// for.
    pub fn loading(urgency: u64) -> Self {
        Self {
            picture: GifPicture::Loading,
            size: (0, 0),
            urgency: Arc::new(AtomicU64::new(urgency)),
            cancel: tokio::sync::watch::channel(false).0,
        }
    }

    /// It's loaded at `size`, and no longer at what it was before: what tells
    /// the one that loads it once nobody waits for it.
    pub fn ask(&mut self, size: (u32, u32)) -> tokio::sync::watch::Receiver<bool> {
        let (cancel, cancelled) = tokio::sync::watch::channel(false);
        self.size = size;
        std::mem::replace(&mut self.cancel, cancel).send_replace(true);
        cancelled
    }

    /// The picture, once it came.
    pub fn decoded(&self) -> Option<&Arc<Picture>> {
        match &self.picture {
            GifPicture::Shown(picture) => Some(picture),
            _ => None,
        }
    }

    pub fn shown(&self) -> bool {
        matches!(self.picture, GifPicture::Shown(_))
    }

    /// To fit `width` by `height` it would be larger by more than a tenth, and
    /// it filled the size it was asked for at: a larger one would be sharper.
    /// A picture smaller than that keeps its own size, larger or not.
    pub fn outgrown(&self, width: u32, height: u32) -> bool {
        let GifPicture::Shown(picture) = &self.picture else {
            return false;
        };
        let (asked_width, asked_height) = self.size;
        let filled = picture.width + 1 >= asked_width || picture.height + 1 >= asked_height;
        filled
            && u64::from(width) * 10 > u64::from(picture.width) * 11
            && u64::from(height) * 10 > u64::from(picture.height) * 11
    }
}

#[derive(Clone, Debug, Default)]
pub struct GifPicker {
    pub open: bool,
    pub view: GifView,
    /// The search field: a search, or in Favorites a filter. It stays as it
    /// was when the picker opens again, as Discord's does.
    pub query: String,
    /// The home's trending terms, kept once they came, and a GIF for its
    /// "Trending GIFs" tile.
    pub categories: Vec<GifCategory>,
    pub trending_preview: Option<Gif>,
    pub home_loading: bool,
    pub home_error: Option<String>,
    /// The GIFs found: a search's, or those trending.
    pub results: Vec<Gif>,
    /// What they're for: a search, or `None` for those trending; `None`
    /// outside while nothing was asked.
    pub results_for: Option<Option<String>>,
    pub loading: bool,
    pub error: Option<String>,
    /// Terms to try instead, for the search shown.
    pub suggestions: Vec<String>,
    pub suggested: Option<String>,
    /// The pictures of the GIFs in sight and near it, and on a desktop those
    /// of every favourite and of the home, whether or not the picker is open.
    pub pictures: HashMap<String, AskedPicture>,
    /// How often the list has said what's near it.
    pub shown: u64,
    /// The favourites were asked for, and those shown are Discord's rather
    /// than those kept on disk.
    pub favorites_asked: bool,
    pub favorites_fresh: bool,
    /// This start asked for what the picker fetches ahead.
    pub prefetched: bool,
    /// Stars used before Discord's favourites came, each adding a GIF or
    /// taking one out: they show at once and reach Discord's once they come,
    /// so a change made elsewhere meanwhile stays.
    pub starred: Vec<(Gif, bool)>,
    /// The favourites' pictures were asked for, to hold them all, and none
    /// let go of since.
    pub held: bool,
    /// The favourites whose picture can't be had, as the network last said.
    pub missing: HashSet<String>,
    /// The pictures that didn't come since the picker opened. The next time it
    /// opens tries them again.
    pub failed: HashSet<String>,
    /// Counts the changes to `missing` and `failed`.
    pub hidden_changed: u32,
}

impl GifPicker {
    /// Whether the picker leaves out the GIF whose picture is at `src`, as it
    /// has none to show.
    pub fn hides(&self, src: &str) -> bool {
        src.is_empty() || self.missing.contains(src) || self.failed.contains(src)
    }

    pub fn missing_came(&mut self, missing: Vec<String>) {
        let missing = missing.into_iter().collect();
        if self.missing != missing {
            self.missing = missing;
            self.hidden_changed += 1;
        }
    }

    /// The picture at `src` came, or can't be had. One shown already stays.
    pub fn picture_ended(&mut self, src: &str, came: bool) {
        let changed = if came {
            self.missing.remove(src) | self.failed.remove(src)
        } else {
            let asked = self.pictures.get(src);
            asked.is_some_and(|asked| !asked.shown()) && self.failed.insert(src.to_owned())
        };
        self.hidden_changed += u32::from(changed);
    }

    pub fn try_failed_again(&mut self) {
        self.hidden_changed += u32::from(!self.failed.is_empty());
        self.failed.clear();
    }

    /// The addresses of the home's pictures: the terms' and "Trending GIFs"'.
    pub fn home(&self) -> impl Iterator<Item = &str> {
        self.categories
            .iter()
            .map(|category| category.src.as_str())
            .chain(self.trending_preview.iter().map(|gif| gif.src.as_str()))
    }

    /// The search the results are for, once they're a search's.
    pub fn searched(&self) -> Option<&str> {
        self.results_for.as_ref()?.as_deref()
    }
}

impl AppState {
    /// The favourites the picker lists: the newest first, those whose page
    /// has the filter's letters when there is one, as Discord's client
    /// filters them, without those that have no picture to show.
    pub fn shown_favorite_gifs(&self) -> Vec<&FavoriteGif> {
        let squash = |text: &str| -> String {
            text.chars()
                .filter(|c| !matches!(c, '-' | '_' | ' '))
                .flat_map(char::to_lowercase)
                .collect()
        };
        let filter = squash(&self.gifs.query);
        let mut favorites: Vec<&FavoriteGif> = self
            .favorite_gifs
            .iter()
            .flatten()
            .filter(|favorite| !self.gifs.hides(&favorite.src))
            .filter(|favorite| filter.is_empty() || squash(&favorite.url).contains(&filter))
            .collect();
        favorites.sort_by_key(|favorite| std::cmp::Reverse(favorite.order));
        favorites
    }

    /// The favourite whose picture the home's Favorites card shows.
    pub fn favorites_cover(&self) -> Option<&FavoriteGif> {
        let mut favorites = self.favorite_gifs.iter().flatten();
        favorites.find(|favorite| !self.gifs.hides(&favorite.src))
    }

    pub fn is_favorite_gif(&self, url: &str) -> bool {
        self.favorite_gifs
            .iter()
            .flatten()
            .any(|favorite| favorite.url == url)
    }

    /// The GIF picker is offered: in a room whose network searches GIFs, which
    /// this account can write in.
    pub fn can_pick_gifs(&self) -> bool {
        !self.preview
            && self.selected.as_deref().is_some_and(|room| {
                Network::of(room).info().rooms.contains(Capability::Gifs) && self.can_write_in(room)
            })
    }
}
