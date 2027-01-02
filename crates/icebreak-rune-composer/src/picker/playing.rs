//! Which pictures of the picker's list play: those in view, as the list
//! scrolls, and those around it, which are made ready to start as they come
//! in. A tile holds its picture's frames, so a scroll builds nothing again.

use std::cell::Cell;

use icebreak_app_state::{GifPicture, GifView};
use icebreak_model::chat::Picture;
use icebreak_rune_kit::{pictures, window::Window};
use rune::{ScrollPos, Tx};

use super::{PickerTab, emoji, gif_cache, stickers};

/// What's above the first GIF inside its list.
const GIFS_TOP: f32 = 11.0;
/// How many views of tiles are ready in the way the list last went, and in
/// the other.
const AHEAD: f32 = 1.5;
const BEHIND: f32 = 0.5;
/// A tile this near the view plays already.
const EDGE: f32 = 24.0;

/// Where the list is.
#[derive(Clone, Copy, Default)]
pub(super) struct Place {
    pub top: f32,
    pub tall: f32,
    /// It last went up.
    pub up: bool,
}

/// A tile with a picture, by a number of its own in the list, and where it's
/// drawn there.
pub(super) struct Tile<'a> {
    pub at: usize,
    pub y: f32,
    pub height: f32,
    pub src: &'a str,
}

impl Tile<'_> {
    /// Whether any of it is less than `edge` outside the view.
    pub fn in_view(&self, place: Place, edge: f32) -> bool {
        self.y < place.top + place.tall + edge && self.y + self.height > place.top - edge
    }
}

thread_local! {
    static PLACE: Cell<Place> = const { Cell::new(Place { top: 0.0, tall: 0.0, up: false }) };
}

/// Where the list was last scrolled to.
pub(super) fn place() -> Place {
    PLACE.get()
}

/// The list is now at `at`, in the frame about to be drawn.
pub(super) fn scrolled(w: &Window, at: ScrollPos, tx: &mut Tx) {
    let (before, top) = (PLACE.get(), at.offset[1]);
    PLACE.set(Place {
        top,
        tall: at.viewport[1],
        up: top < before.top || (before.up && top == before.top),
    });
    if play(w) {
        pictures::wake(tx);
    }
    tx.live_only();
}

/// The address of the scrolled list.
pub(super) fn list(w: &Window) -> &'static str {
    match w.picker.tab {
        PickerTab::Gifs => "picker/gif/scroll",
        PickerTab::Emoji | PickerTab::Stickers => "picker/scroll",
    }
}

/// Goes through the tiles between `from` and `to`, down the list.
pub(super) fn tiles(w: &Window, from: f32, to: f32, each: &mut dyn FnMut(Tile<'_>)) {
    match w.picker.tab {
        PickerTab::Gifs if w.client.state().gifs.view == GifView::Home => {}
        PickerTab::Gifs => {
            let plan = gif_cache::get_or_build(w);
            for at in plan.masonry.between(from - GIFS_TOP, to - GIFS_TOP) {
                let place = plan.masonry.places[at];
                each(Tile {
                    at,
                    y: place.y + GIFS_TOP,
                    height: place.height,
                    src: &plan.items[at].src,
                });
            }
        }
        PickerTab::Emoji => emoji::tiles(w, from, to, each),
        PickerTab::Stickers => stickers::tiles(w, from, to, each),
    }
}

/// The picture a tile of the list shows, once it's here.
pub(super) fn picture<'a>(w: &'a Window, src: &str) -> Option<&'a Picture> {
    if w.picker.tab != PickerTab::Gifs {
        return w.client.state().pictures.get(src).map(AsRef::as_ref);
    }
    match &w.client.state().gifs.pictures.get(src)?.picture {
        GifPicture::Shown(picture) => Some(picture),
        _ => None,
    }
}

/// Has the pictures in view play and those near it ready. Says whether the
/// clock has to tick for one of them to start.
pub(super) fn play(w: &Window) -> bool {
    if !w.picker.open {
        return false;
    }
    let place = PLACE.get();
    let (above, below) = if place.up {
        (AHEAD, BEHIND)
    } else {
        (BEHIND, AHEAD)
    };
    let (from, to) = (
        place.top - place.tall * above,
        place.top + place.tall * (1.0 + below),
    );
    let mut starts = false;
    // A picture with a tile in each of two sections plays for either.
    for playing in [false, true] {
        tiles(w, from, to, &mut |tile| {
            if tile.in_view(place, EDGE) == playing
                && let Some(picture) = picture(w, tile.src)
            {
                starts |= pictures::play(picture, playing);
            }
        });
    }
    // Their first frames were asked for above, all at once.
    tiles(w, place.top, place.top + place.tall, &mut |tile| {
        if let Some(picture) = picture(w, tile.src) {
            pictures::ready(picture);
        }
    });
    starts
}
