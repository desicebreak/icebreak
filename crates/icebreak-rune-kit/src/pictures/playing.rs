//! Which animated pictures move just now: Settings' "Play animations" and
//! its switches for each kind, and the picture under the pointer.

use std::cell::Cell;

use rune::{El, el};

/// What a picture is, to Settings' "Animate GIFs", "Animate stickers",
/// "Animate emoji" and "Animate other images".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Gif,
    Sticker,
    Emoji,
    Other,
}

impl Kind {
    const ALL: [Kind; 4] = [Kind::Gif, Kind::Sticker, Kind::Emoji, Kind::Other];

    /// The key `layout.toml` keeps whether this kind plays under.
    pub fn pref(self) -> &'static str {
        match self {
            Kind::Gif => "animate_gifs",
            Kind::Sticker => "animate_stickers",
            Kind::Emoji => "animate_emoji",
            Kind::Other => "animate_other_images",
        }
    }
}

/// Which pictures move, of the kinds that may.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Moving {
    #[default]
    All,
    /// Only the one the pointer is on.
    Hovered,
    None,
}

thread_local! {
    /// Which kinds may play, in `Kind::ALL`'s order; set as the prefs change.
    static PLAYS: Cell<[bool; 4]> = const { Cell::new([true; 4]) };
    static MOVING: Cell<Moving> = const { Cell::new(Moving::All) };
    /// The picture the pointer is on, while only that one moves.
    static HOVERED: Cell<Option<u64>> = const { Cell::new(None) };
    /// What moves changed, and the view hasn't been drawn since.
    static CHANGED: Cell<bool> = const { Cell::new(false) };
}

/// Takes in which kinds of picture Settings lets play. Called once per
/// change to the prefs, never in the view.
pub fn set_playing(prefs: &crate::prefs::Prefs) {
    let now = Kind::ALL.map(|kind| prefs.flag(kind.pref(), true));
    if PLAYS.replace(now) != now {
        CHANGED.set(true);
    }
}

/// Whether a picture of this kind may move.
pub fn plays(kind: Kind) -> bool {
    PLAYS.get()[kind as usize]
}

/// Has the pictures `moving` says move from the next frame.
pub(crate) fn set_moving(moving: Moving) {
    if MOVING.replace(moving) != moving {
        HOVERED.set(None);
        CHANGED.set(true);
    }
}

/// Whether the picture `id` moves now, its kind allowing.
pub(super) fn moves(id: u64) -> bool {
    match MOVING.get() {
        Moving::All => true,
        Moving::Hovered => HOVERED.get() == Some(id),
        Moving::None => false,
    }
}

/// How `id` plays, to tell a text kept as it was drawn from one to draw.
pub(super) fn stamp(id: u64) -> u64 {
    MOVING.get() as u64 * 2 + u64::from(moves(id))
}

/// Whether what moves changed since this was last asked.
pub(super) fn take_change() -> bool {
    CHANGED.replace(false)
}

pub(super) fn changed() -> bool {
    CHANGED.get()
}

/// `picture`, the one with `id`, which starts as the pointer comes onto it
/// where only such a one moves.
pub(super) fn follow_pointer(picture: El, id: u64) -> El {
    if MOVING.get() != Moving::Hovered {
        return picture;
    }
    // Over it rather than on it: what the picture is in may listen itself.
    let over = el().absolute(0.0, 0.0).w_full().h_full();
    picture.child(over.on_hover_change_any(move |on, tx| {
        let now = HOVERED.get();
        let next = if on {
            Some(id)
        } else {
            now.filter(|at| *at != id)
        };
        if now != next {
            HOVERED.set(next);
            CHANGED.set(true);
            super::wake(tx);
        }
    }))
}
