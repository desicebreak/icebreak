//! A theme's `layout`: where the window's panes sit and how a message is
//! laid out, from closed lists.
//!
//! `layout` moves what the stock window already has: the server rail to the
//! left, right or top, the member list to either side or away, the composer
//! above or below the messages, and messages as Icebreak draws them (`flat`),
//! as a phone's messenger does (`bubbles`), as a terminal's chat log does
//! (`irc`) or as cards. It also sets the width of every hairline and which
//! outlines are dashed or dotted, and may cut people's names from a set of
//! fonts, letter by letter, as a ransom note.

use std::collections::BTreeMap;

use std::path::PathBuf;

use serde_json::Value;

use super::lists::{ChannelRows, MemberRows, RailTiles};

use super::package::art::{Layer, MAX_LAYERS, Source, read_layer};

use super::package::{
    Error, Paint, Shadow, colour_at, named, number, object, paint_at, read_shadow, relative,
};

/// The most pictures one card carries.
pub const MAX_CARD_ART: usize = 4;

/// The most pictures one of a card's places picks from, group by group.
pub const MAX_CARD_CHOICES: usize = 6;

/// The widest a card's picture is, in logical pixels; it never shows wider
/// than its card.
pub const MAX_CARD_ART_WIDTH: f32 = 1600.0;

/// Declares a closed list of names: the enum, its names in `theme.toml`, and
/// its index, which the interface reads as an int.
macro_rules! closed {
    ($(#[$meta:meta])* $name:ident { $($(#[$vmeta:meta])* $variant:ident => $text:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum $name {
            #[default]
            $($(#[$vmeta])* $variant),+
        }

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            pub fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => $text),+
                }
            }

            pub fn named(name: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|item| item.name() == name)
            }

            /// Its place in [`Self::ALL`]: what the interface is told.
            pub fn index(self) -> i32 {
                Self::ALL.iter().position(|item| *item == self).unwrap_or(0) as i32
            }
        }
    };
}

mod read_bubble;
mod read_card_art;

pub use read_bubble::*;
pub use read_card_art::*;

pub(super) use closed;

closed! {
    /// Which edge of the window the server rail runs along.
    RailSide {
        Left => "left",
        Right => "right",
        Top => "top",
        /// No rail: the sidebar is one tree, as a file explorer shows one,
        /// of the direct messages, the servers and folders, and the open
        /// server's channels under it.
        Tree => "tree",
        /// No rail: a theme's top bar's workspaces switch servers.
        Hidden => "hidden",
    }
}

closed! {
    /// Where the member list docks, or that it doesn't.
    MembersSide {
        Right => "right",
        Left => "left",
        Hidden => "hidden",
        /// On the right as a narrow strip of avatars that opens to the
        /// whole list while the pointer is on it.
        Collapsed => "collapsed",
    }
}

closed! {
    /// How the member list lays out its people.
    MembersStyle {
        /// A row each, as stock.
        List => "list",
        /// Square tiles, several across, each the avatar with the name under it.
        Grid => "grid",
    }
}

closed! {
    /// Whether the composer sits under the messages or over them.
    ComposerSide { Bottom => "bottom", Top => "top" }
}

closed! {
    /// How a message is laid out.
    MessageStyle {
        /// Avatar, name and time over the text, as stock.
        Flat => "flat",
        /// Each message in a bubble; your own on the right without a name, as
        /// a phone's messenger shows them.
        Bubbles => "bubbles",
        /// One line a message: a time column, the name right-aligned in its
        /// own column, then the text, as a terminal's chat log.
        Irc => "irc",
        /// Each run of messages from one person on a card of its own, which
        /// a theme may tilt a little, as scraps pasted on a page.
        Cards => "cards",
    }
}

closed! {
    /// How an outline is drawn.
    Stroke { Solid => "solid", Dashed => "dashed", Dotted => "dotted" }
}

closed! {
    /// The outlines a theme may dash or dot.
    BorderPlace {
        Composer => "composer",
        Card => "card",
        Menu => "menu",
        Dialog => "dialog",
        Tooltip => "tooltip",
        /// A card or bubble around messages (`cards`, `bubbles`).
        Message => "message",
        Embed => "embed",
        Code => "code",
        Tile => "tile",
        /// The day and "New" lines across the messages.
        Divider => "divider",
        /// The bar of actions over a message under the pointer.
        Actions => "actions",
        /// The edges between the rail, the sidebar, the conversation and
        /// the member list: drawn only when a theme names them.
        Panes => "panes",
    }
}

/// A dashed or dotted outline. Its width and colour follow the surface's
/// `shape` border, then the stock outline, unless set here.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Border {
    pub stroke: Stroke,
    /// Pixels of each dash; a dot is as long as the line is wide.
    pub dash: f32,
    /// Pixels between dashes or dots.
    pub gap: f32,
    pub width: Option<f32>,
    /// ARGB.
    pub colour: Option<u32>,
}

/// The `irc` message style's columns.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Irc {
    /// Pixels of the time column, 0 to hide it.
    pub time_width: Option<f32>,
    /// Pixels of the name column; a longer name is cut short.
    pub nick_width: Option<f32>,
    /// Between the name and the text, such as `│` or `>`; at most 3 characters.
    pub separator: Option<String>,
    /// The separator drawn on every line of a message, the wrapped ones
    /// too, as a rule down the gutter its text hangs from, rather than on
    /// its first line only.
    pub rule: Option<bool>,
}

/// The `bubbles` message style.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bubbles {
    /// The widest a bubble grows, as a percentage of the column (40–95).
    pub max_width: Option<f32>,
    /// Grounds of your own bubbles and everyone else's, a colour or a
    /// gradient, and the text on your own (ARGB); the others' text is `text`.
    pub own: Option<Paint>,
    pub other: Option<Paint>,
    pub own_text: Option<u32>,
    /// Corner radius in pixels.
    pub radius: Option<f32>,
    /// Pictures laid on each of your own bubbles and on everyone else's,
    /// over the ground and under the text, such as a gel's gloss: at most
    /// four each, still.
    pub own_art: Vec<Layer>,
    pub other_art: Vec<Layer>,
    /// A drawn gel on each of your own bubbles and on everyone else's: a
    /// gloss over the top, a glow along the bottom, a rim and a shadow.
    /// Nothing is drawn unless set.
    pub own_gel: Gel,
    pub other_gel: Gel,
    /// Pixels inside a bubble, across and down (12 and 6 unset).
    pub padding: Option<(f32, f32)>,
}

/// A bubble's top and bottom padding when the theme sets none.
pub const BUBBLE_PADDING: (f32, f32) = (12.0, 6.0);

/// Shapes drawn on a bubble, crisp at any size, as a glossy gel button's:
/// each part is optional.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gel {
    pub gloss: Option<Gloss>,
    pub glow: Option<Glow>,
    /// ARGB: a 1-pixel light line just inside the edge, brightest at the
    /// top and again, fainter, along the bottom.
    pub rim_light: Option<u32>,
    /// ARGB: a 1-pixel line on the edge itself.
    pub rim_dark: Option<u32>,
    pub shadow: Option<Shadow>,
}

impl Gel {
    pub fn is_empty(&self) -> bool {
        *self == Gel::default()
    }
}

/// The gloss: a rounded shape inset from the bubble's top, its colour
/// fading from `from` to `to` (alphas) downward, ending in a clean edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gloss {
    /// ARGB; its alpha scales `from` and `to`.
    pub colour: u32,
    pub from: f32,
    pub to: f32,
    /// A share of the bubble's height (0.1–0.8)...
    pub height: f32,
    /// ...but never more pixels than this (4–96).
    pub max: f32,
    /// Pixels in from the sides and down from the top.
    pub inset: (f32, f32),
    /// Its corners' radius; the bubble's less the inset when unset.
    pub radius: Option<f32>,
}

impl Gloss {
    /// The most of its colour the gloss lays on anything at or below `y`
    /// pixels from the bubble's top, on any bubble: the band is tallest,
    /// and fades slowest, at `max`.
    pub fn alpha_below(&self, y: f32) -> f32 {
        let (top, bottom) = (self.inset.1, self.inset.1 + self.max);
        let at =
            |y: f32| self.from + (self.to - self.from) * ((y - top) / self.max).clamp(0.0, 1.0);
        let strength = f32::from(u8::try_from(self.colour >> 24).unwrap_or(255)) / 255.0;
        let most = if y >= bottom {
            0.0
        } else if self.from >= self.to {
            at(y.max(top))
        } else {
            self.to
        };
        most * strength
    }
}

/// A soft light rising from the bubble's bottom edge, as light refracted
/// through a gel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glow {
    /// ARGB at the very bottom, fading to nothing `height` pixels up.
    pub colour: u32,
    pub height: f32,
}

impl Glow {
    /// The most of its colour the glow lays `y` pixels or more above the
    /// bubble's bottom.
    pub fn alpha_above(&self, y: f32) -> f32 {
        let strength = f32::from(u8::try_from(self.colour >> 24).unwrap_or(255)) / 255.0;
        strength * (1.0 - y / self.height).clamp(0.0, 1.0)
    }
}

/// The `cards` message style.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cards {
    /// The most a card leans either way, in degrees (0–4); each card takes
    /// its own lean in that range from who and when. Only the card leans:
    /// text never rotates.
    pub tilt: Option<f32>,
    /// Pixels between cards.
    pub gap: Option<f32>,
    /// Pixels inside a card.
    pub padding: Option<f32>,
    /// ARGB ground of a card; `raised` when not set.
    pub ground: Option<u32>,
    /// Each card's shadow, a hard offset when its blur is 0.
    pub shadow: Option<Shadow>,
    /// Pictures pasted on each card, such as a strip of tape over its top
    /// edge: they lean with it.
    pub art: Vec<CardArt>,
    /// Words on the card's tab: over its first picture, or a tab of their own.
    pub tab: Option<CardTab>,
    /// Pixels each card steps aside, to the left or the right by its
    /// group, so cards down the page alternate sides (0–48).
    pub stagger: Option<f32>,
    /// A hovered or mentioned card's tint lies over its pictures too.
    pub tint_art: bool,
}

/// The words on a message card's tab, such as its author's name.
#[derive(Clone, Debug, PartialEq)]
pub struct CardTab {
    /// Plain text, with `{name}` for the author and `{time}` for the time.
    pub text: String,
    /// The type role whose face it takes: `labels` when unset.
    pub role: Option<super::package::Role>,
    pub size: Option<f32>,
    pub weight: Option<i32>,
    /// ARGB; `text` when unset.
    pub colour: Option<u32>,
    pub uppercase: bool,
    /// ARGB ground of a tab of its own, where the card has no picture.
    pub ground: Option<u32>,
}

/// The member list as tiles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    /// Tiles across (2–6).
    pub columns: u32,
    /// Pixels of each avatar (32–96).
    pub size: f32,
}

impl Default for Grid {
    fn default() -> Self {
        Self {
            columns: 3,
            size: 56.0,
        }
    }
}

/// The sidebar as one tree, with `rail: "tree"`.
#[derive(Clone, Debug, PartialEq)]
pub struct Tree {
    /// Opening a folder closes the others (`one`), or leaves them (`many`).
    pub expand_many: bool,
    /// The root line and the direct messages' row.
    pub root: String,
    pub dms: String,
}

impl Default for Tree {
    fn default() -> Self {
        Self {
            expand_many: false,
            root: "~/".into(),
            dms: "dm".into(),
        }
    }
}

/// A picture on a card's top or bottom edge, leaning with the card.
#[derive(Clone, Debug, PartialEq)]
pub struct CardArt {
    /// The picture or texture, with its opacity, blend (with the card's
    /// ground), blur, dim and colour. Fit is within `size`.
    pub layer: Layer,
    /// Other pictures this place picks from, card by card, with the same
    /// settings; the layer's own picture is the first choice.
    pub choices: Vec<PathBuf>,
    /// As wide as the card (`"size": ["full", 18]`).
    pub full: bool,
    /// Across the card, 0 its left and 1 its right.
    pub across: f32,
    /// On the card's bottom edge rather than its top.
    pub bottom: bool,
    /// Logical pixels, width and height; the picture's own size when unset.
    pub size: Option<(f32, f32)>,
    /// Logical pixels it moves from its place on the edge.
    pub offset: (f32, f32),
    /// Degrees it turns beyond the card's own lean.
    pub rotation: f32,
}

/// The keys a card's picture takes beyond a layer's.
const CARD_ART_KEYS: [&str; 3] = ["size", "offset", "rotation"];

/// People's names cut letter by letter from different fonts, each letter on a
/// scrap of its own, as a ransom note: `"names": { "style": "ransom", … }`.
/// Someone's own name style wins, and the person can turn it off with *Plain
/// names*.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Names {
    /// Font files in the theme's folder that the letters cycle through
    /// (2–8); the names and body faces when none are listed.
    pub fonts: Vec<PathBuf>,
    /// ARGB `(ground, ink)` pairs the letters' scraps cycle through, at most 6.
    pub papers: Vec<(u32, u32)>,
}

#[cfg(test)]
mod tests;
