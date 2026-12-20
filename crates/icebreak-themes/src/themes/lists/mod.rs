//! A theme's lists: the server rail's tiles (`layout.rail_tiles`), the
//! channel list's rows (`layout.channel_rows`) and the member list's rows
//! (`layout.member_rows`), from closed lists and ranges.
//!
//! Each list keeps the stock rows' behaviour (labels, keys, menus, drag) and
//! only changes how a row is drawn: its size, font, art behind and over it,
//! a selected look, a mark for hover, and short text at its right. Art is
//! one layer or a list of up to three, picked per item by a seed that comes
//! from the item's id, so a server keeps its frame through restarts and
//! reorders. Every key defaults to the stock look; a theme without these
//! blocks changes nothing.

use serde_json::Value;

use std::fmt::Write as _;

use super::layout::closed;

use super::package::art::{Fit, Layer, Source, read_layer};

use super::package::{Error, colour_at, named, number, object};

mod channel_selected;
mod files;
mod read;
mod read_tile_art;

pub use channel_selected::*;
pub use files::*;
pub use read::*;
pub use read_tile_art::*;

/// The most pictures an art slot picks between.
pub const MOST_CHOICES: usize = 3;

closed! {
    /// A rail tile's outline.
    RailShape { Square => "square", Circle => "circle", Card => "card", Ticket => "ticket", Tall => "tall" }
}

impl RailShape {
    /// Its width and height when the theme gives none.
    pub fn size(self) -> (f32, f32) {
        match self {
            Self::Square | Self::Circle => (48.0, 48.0),
            Self::Card => (44.0, 52.0),
            Self::Ticket => (56.0, 40.0),
            Self::Tall => (40.0, 64.0),
        }
    }
}

closed! {
    /// What an item does under the pointer, beyond the stock ground.
    HoverKind { None => "none", Magnify => "magnify", Lift => "lift", Tilt => "tilt" }
}

impl HoverKind {
    /// The amount it takes when the theme gives none, and its range.
    pub fn amount(self) -> (f32, (f32, f32)) {
        match self {
            Self::None => (0.0, (0.0, 0.0)),
            Self::Magnify => (1.12, (1.02, 1.25)),
            Self::Lift => (3.0, (1.0, 6.0)),
            Self::Tilt => (3.0, (1.0, 8.0)),
        }
    }
}

closed! {
    /// The ground a row lights to under the pointer.
    HoverGround { None => "none", Hover => "hover", RowHover => "row-hover" }
}

closed! {
    /// Where a rail tile's name goes.
    LabelPlace { None => "none", Below => "below", Inside => "inside" }
}

closed! {
    /// How text is cased.
    Case { AsIs => "as-is", Upper => "upper", Lower => "lower" }
}

closed! {
    /// The theme's type role a list's text takes its face, size and weight
    /// from.
    FontRole { Body => "body", Names => "names", Labels => "labels", Headings => "headings", Code => "code", Small => "small" }
}

closed! {
    /// Where the rail's focus ring goes: round the whole tile, or round the
    /// frame's picture window.
    FocusPlace { Tile => "tile", Window => "window" }
}

closed! {
    /// What marks an unread channel at the row's right.
    UnreadMark { Badge => "badge", Glyph => "glyph", None => "none" }
}

closed! {
    /// How a member's presence shows.
    StatusStyle { Dot => "dot", Glyph => "glyph", Text => "text", None => "none" }
}

closed! {
    /// The line under a member's name.
    SubLine { Activity => "activity", Role => "role", None => "none" }
}

closed! {
    /// How a category heading's words are drawn.
    HeaderStyle { Plain => "plain", Ransom => "ransom" }
}

closed! {
    /// The edge pill beside a rail tile.
    PillMode { On => "on", Off => "off", Unread => "unread" }
}

/// One picture in an art slot: a layer as `art.surfaces` takes it (no
/// drift), its drawn size and place, its own turn, its nine-slice edges and,
/// on a frame, where the server picture or avatar sits inside it.
#[derive(Clone, Debug, PartialEq)]
pub struct TileArt {
    pub layer: Layer,
    /// Logical pixels; the slot's box when `None`.
    pub size: Option<(f32, f32)>,
    /// Logical pixels it moves from its place.
    pub offset: (f32, f32),
    /// Degrees it turns, on top of the item's tilt.
    pub rotation: f32,
    /// Nine-slice edges in the picture's own pixels, top, right, bottom
    /// and left: the corners keep their size as it stretches.
    pub slice: Option<[f32; 4]>,
    /// On a frame: where the picture sits inside it, x, y, width and
    /// height in logical pixels.
    pub window: Option<[f32; 4]>,
    /// The picture's pixels per logical pixel: 2 for art drawn @2x.
    pub density: f32,
    /// Pixel art: drawn with hard edges when scaled, never smoothed.
    pub pixelated: bool,
    /// The window's corner radius, its fifth number.
    pub window_radius: f32,
}

/// The keys an art slot's picture takes beyond a layer's.
const TILE_ART_KEYS: [&str; 7] = [
    "size",
    "offset",
    "rotation",
    "slice",
    "window",
    "density",
    "pixelated",
];

/// A glyph, or a picture, for a mark such as an unread star or a status.
#[derive(Clone, Debug, PartialEq)]
pub enum Glyph {
    Text(String),
    Art(TileArt),
}

/// A rail tile's selected look.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RailSelected {
    pub frame: Option<TileArt>,
    pub over: Option<TileArt>,
    /// Logical pixels; on a right rail +x is toward the window's edge,
    /// mirrored on a left one.
    pub offset: (f32, f32),
    pub scale: Option<f32>,
    /// Milliseconds `over` scales in from 1.4 when the tile becomes selected.
    pub stamp_ms: f32,
}

/// `layout.rail_tiles`.
#[derive(Clone, Debug, PartialEq)]
pub struct RailTiles {
    pub shape: RailShape,
    pub width: f32,
    pub height: f32,
    pub radius: f32,
    pub gap: f32,
    pub pad: f32,
    pub tilt: f32,
    pub label: LabelPlace,
    pub label_font: FontRole,
    pub label_size: f32,
    pub label_colour: Option<u32>,
    pub label_ground: Option<u32>,
    pub label_case: Case,
    /// Where an `inside` label sits in the tile, x, y, width and height.
    pub label_box: Option<[f32; 4]>,
    pub frame: Vec<TileArt>,
    pub over: Vec<TileArt>,
    pub below: Option<TileArt>,
    pub between: Option<TileArt>,
    pub between_height: f32,
    pub reflection: bool,
    pub hover: HoverKind,
    pub hover_amount: f32,
    pub hover_ms: f32,
    pub selected: RailSelected,
    pub pill: PillMode,
    pub focus: FocusPlace,
    pub folder_frame: Option<TileArt>,
    pub folder_open_frame: Option<TileArt>,
    /// The line under the home tile; the stock one when `None`.
    pub divider: Option<Divider>,
    pub badge: MentionBadge,
    /// The focus ring's corner, on a `tile` ring.
    pub focus_radius: Option<f32>,
    /// A frameless folder's fill, and its servers' pictures' size.
    pub folder_colour: Option<u32>,
    pub folder_mini: Option<f32>,
    /// Art over the add button, such as a power light.
    pub foot: Option<TileArt>,
    /// Art under the tiles, up to three layers (a ground, a column).
    pub ground: Vec<TileArt>,
    /// The add button as a tile in the theme's tile shape, and the room above it.
    pub add_gap: Option<f32>,
}

/// A short line across the rail.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Divider {
    pub size: (f32, f32),
    pub colour: u32,
    pub dotted: bool,
}

impl RailTiles {
    /// The rail's width for these tiles: the stock 72 unless they need
    /// more, at most 96.
    pub fn rail_width(&self) -> f32 {
        (self.width + 2.0 * self.pad + 2.0 * self.selected.offset.0.abs() + 8.0).clamp(72.0, 96.0)
    }

    /// One summary line for `icebreak theme check`.
    pub fn summary(&self) -> String {
        let mut line = format!(
            "rail tiles: {} {}×{}, label {}",
            self.shape.name(),
            self.width,
            self.height,
            self.label.name()
        );
        if !self.frame.is_empty() {
            let _ = write!(
                line,
                ", {} frame{}",
                self.frame.len(),
                plural(self.frame.len())
            );
        }
        if self.hover != HoverKind::None {
            let _ = write!(line, ", hover {} {}", self.hover.name(), self.hover_amount);
        }
        if self.selected.offset != (0.0, 0.0) {
            let _ = write!(
                line,
                ", selected offset {},{}",
                self.selected.offset.0, self.selected.offset.1
            );
        }
        if self.reflection {
            line += ", reflection";
        }
        line
    }
}

impl ChannelRows {
    /// One summary line for `icebreak theme check`.
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if let Some(height) = self.height {
            parts.push(format!("{height} px"));
        }
        if let Some(font) = self.font {
            parts.push(format!("{} face", font.name()));
        }
        if !self.frame.is_empty() {
            parts.push(format!(
                "{} frame{}",
                self.frame.len(),
                plural(self.frame.len())
            ));
        }
        if self.fit_text {
            parts.push("fitted to the name".into());
        }
        if self.tilt > 0.0 {
            parts.push(format!("tilt ±{}°", self.tilt));
        }
        if self.selected.underline.is_some() {
            parts.push("selected underline".into());
        }
        if !self.selected.prefix.is_empty() {
            parts.push("selected prefix".into());
        }
        if !self.meta.voice.is_empty() {
            parts.push("custom voice counts".into());
        }
        if !self.headers.text.is_empty() {
            parts.push("custom headings".into());
        }
        if let Some(rule) = self.server_rule {
            parts.push(format!(
                "{} header rule",
                match rule.style {
                    RuleStyle::Solid => "solid",
                    RuleStyle::Dashed => "dashed",
                    RuleStyle::Dotted => "dotted",
                }
            ));
        }
        format!(
            "channel rows: {}",
            if parts.is_empty() {
                "stock".into()
            } else {
                parts.join(", ")
            }
        )
    }
}

impl MemberRows {
    /// One summary line for `icebreak theme check`.
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if let Some(height) = self.height {
            parts.push(format!("{height} px"));
        }
        if let Some(size) = self.avatar.size {
            parts.push(if size == 0.0 {
                "no avatar".into()
            } else {
                format!("{size} px avatar")
            });
        }
        if !self.frame.is_empty() {
            parts.push(format!(
                "{} frame{}",
                self.frame.len(),
                plural(self.frame.len())
            ));
        }
        if self.meta.is_set() {
            parts.push("meta words".into());
        }
        if let Some(status) = self.status {
            parts.push(format!("status {}", status.name()));
        }
        if self.badge.is_some() {
            parts.push("online badges".into());
        }
        if !self.headers.text.is_empty() {
            parts.push("custom headings".into());
        }
        format!(
            "member rows: {}",
            if parts.is_empty() {
                "stock".into()
            } else {
                parts.join(", ")
            }
        )
    }
}

/// A hairline between rows, or a picture.
#[derive(Clone, Debug, PartialEq)]
pub enum Separator {
    Line {
        colour: u32,
        width: f32,
        inset: (f32, f32),
    },
    Art {
        art: TileArt,
        height: f32,
    },
}

/// A line under the selected row's name.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Underline {
    pub colour: u32,
    pub width: f32,
    pub offset: f32,
}

/// A rule's stroke.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RuleStyle {
    #[default]
    Solid,
    Dashed,
    Dotted,
}

/// A line under the sidebar's header, the server's name.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rule {
    pub colour: u32,
    pub width: f32,
    pub style: RuleStyle,
    /// Pixels kept from the pane's sides.
    pub inset: f32,
}

#[cfg(test)]
mod tests;
