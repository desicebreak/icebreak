//! A theme's art: pictures and textures on surfaces, overlays above the
//! content, glass panes, text shadows and outlines, particles and the event
//! effects. Everything here is data from closed lists, as the rest of
//! `theme.toml`, which the interface draws. See `docs/theme-packages.md`,
//! *Art*.

use std::collections::BTreeMap;

use std::path::PathBuf;

use serde_json::Value;

use super::{Error, Shadow, colour_at, named, number, object, read_shadow, relative};

/// The most layers one surface stacks.
pub const MAX_LAYERS: usize = 4;

/// The most overlays a variant lays over the window.
pub const MAX_OVERLAYS: usize = 6;

/// The most particle sets a variant declares.
pub const MAX_PARTICLES: usize = 4;

macro_rules! closed {
    ($(#[$meta:meta])* $name:ident { $($variant:ident = $text:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum $name { $($variant),+ }
        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];
            pub fn name(self) -> &'static str {
                match self { $(Self::$variant => $text),+ }
            }
            pub fn named(text: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|item| item.name() == text)
            }
            pub fn index(self) -> usize {
                Self::ALL.iter().position(|item| *item == self).unwrap_or(0)
            }
        }
    };
}

mod event;
mod read;

pub use event::*;
pub(crate) use read::*;

closed! {
    /// Where art is drawn: under each surface's content, over its ground.
    ArtSurface {
        Window = "window",
        Rail = "rail",
        Sidebar = "sidebar",
        Chat = "chat",
        Members = "members",
        Account = "account",
        Card = "card",
        Dialog = "dialog",
        Composer = "composer",
        Menu = "menu",
        Actions = "actions",
        // The profile docked beside a one-to-one DM.
        ProfilePane = "profile-pane",
        Settings = "settings",
        Embed = "embed",
        Code = "code",
        RowSelected = "row-selected",
        CardOver = "card_over",
        Header = "header",
        Label = "label",
        Footer = "footer",
        // A call's stage, behind its tiles and controls.
        Call = "call",
        // Notes over the window and the conversation.
        Toast = "toast",
        Tooltip = "tooltip",
        // The emoji, GIF and sticker pickers.
        Picker = "picker",
        // Popouts from the header and the title bar.
        Popout = "popout",
        // The panels docked beside the conversation: a thread, search results.
        Aside = "aside",
        // The picture and video viewer, over its dim.
        Lightbox = "lightbox",
    }
}

impl ArtSurface {
    /// The surface a theme names, where `panel`, the account panel's first
    /// name, is still read as `account`.
    pub fn read(text: &str) -> Option<Self> {
        Self::named(if text == "panel" { "account" } else { text })
    }

    /// The colour token of the ground the art lies on, which a blend mixes
    /// with and contrast is checked over.
    pub fn ground(self) -> &'static str {
        match self {
            Self::Window | Self::Chat => "chat",
            Self::Rail => "rail",
            Self::Sidebar => "sidebar",
            Self::Members => "members",
            Self::Account => "account",
            Self::Card | Self::Dialog => "raised",
            Self::Composer => "composer",
            Self::Menu => "menu",
            Self::Actions => "actions",
            Self::ProfilePane => "panel",
            Self::Settings => "panel",
            Self::Embed => "embed",
            Self::Code => "code",
            Self::RowSelected => "row-selected",
            Self::CardOver => "raised",
            Self::Header => "chat",
            Self::Label => "sidebar",
            Self::Footer => "members",
            Self::Call => "stage",
            Self::Toast | Self::Picker => "raised",
            Self::Tooltip => "tooltip",
            Self::Popout => "sidebar",
            Self::Aside => "chat",
            // The viewer's dim isn't a theme's colour: see `fixed_ground`.
            Self::Lightbox => "sunken",
        }
    }

    /// A ground no theme colours, which stands in for `ground`'s: the
    /// viewer's dim is near black in every theme.
    pub fn fixed_ground(self) -> Option<u32> {
        (self == Self::Lightbox).then_some(0xff00_0000)
    }

    /// Whether it lies over its surface's content rather than under it.
    pub fn over(self) -> bool {
        self == Self::CardOver
    }
}

closed! {
    /// How a picture fills its surface.
    Fit { Cover = "cover", Contain = "contain", Tile = "tile", Stretch = "stretch" }
}

closed! {
    /// How a picture mixes with the ground under it. Icebreak mixes it with
    /// the surface's own colour once, as it decodes the picture, so a blend
    /// costs nothing to draw; over a gradient the first stop stands in.
    Blend { Normal = "normal", Multiply = "multiply", Screen = "screen", Overlay = "overlay" }
}

closed! {
    /// Textures Icebreak makes itself, tiled, in the layer's colour.
    Texture { Grain = "grain", Paper = "paper", Kraft = "kraft", Noise = "noise", Halftone = "halftone" }
}

/// Where a layer's picture comes from.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// A PNG, JPEG or WebP in the theme's folder.
    Image(PathBuf),
    Texture(Texture),
}

/// A sprite sheet: frames in rows of `columns`, shown in turn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frames {
    pub count: u32,
    pub columns: u32,
    /// Milliseconds for the whole sheet.
    pub period: f32,
}

/// One picture or texture on a surface, or over the window.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub source: Source,
    pub fit: Fit,
    /// Where it sits when it doesn't fill the surface, 0 to 1 across and down.
    pub position: (f32, f32),
    pub opacity: f32,
    pub blend: Blend,
    /// Pixels of blur, baked in when the picture is decoded.
    pub blur: f32,
    /// Darkens the picture: 0 none, 1 black.
    pub dim: f32,
    /// A tile's size against the picture's own.
    pub scale: f32,
    /// A texture's colour, ARGB.
    pub colour: u32,
    /// Logical pixels a second it slides, looping: clouds, a river.
    pub drift: (f32, f32),
    pub frames: Option<Frames>,
    /// Stays still in Balanced. Drift and sprite sheets are light enough
    /// to run there unless the theme says so.
    pub heavy: bool,
    /// Logical pixels, width and height, of a layer drawn at a fixed size
    /// where `position` puts it, rather than over the whole surface: a
    /// decoration such as a D-pad on a shell.
    pub size: Option<(f32, f32)>,
    /// Logical pixels at the pane's edges its content keeps clear of, so
    /// a decoration drawn there isn't covered: the content is laid out, and
    /// scrolls, inside what's left. `sidebar`, `members`, `chat` and
    /// `composer` take it.
    pub reserve: Option<Reserve>,
}

/// Room a pane's content leaves at each edge, in logical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reserve {
    pub top: f32,
    pub bottom: f32,
    pub left: f32,
    pub right: f32,
}

impl Reserve {
    /// The larger room at each edge.
    pub fn max(self, other: Self) -> Self {
        Self {
            top: self.top.max(other.top),
            bottom: self.bottom.max(other.bottom),
            left: self.left.max(other.left),
            right: self.right.max(other.right),
        }
    }
}

/// The surfaces whose content a layer's `reserve` moves.
pub const RESERVING: [ArtSurface; 4] = [
    ArtSurface::Sidebar,
    ArtSurface::Members,
    ArtSurface::Chat,
    ArtSurface::Composer,
];

/// The most a pane reserves at one edge.
pub const MAX_RESERVE: f32 = 1200.0;

impl Layer {
    /// Whether it moves at all.
    pub fn moves(&self) -> bool {
        self.drift != (0.0, 0.0) || self.frames.is_some_and(|frames| frames.count > 1)
    }
}

closed! {
    /// Procedural layers over the whole window, above the content. None
    /// takes input.
    OverlayKind {
        Image = "image",
        Scanlines = "scanlines",
        Grain = "grain",
        Vignette = "vignette",
        Band = "band",
        Flare = "flare",
        Lcd = "lcd",
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Overlay {
    pub kind: OverlayKind,
    /// The picture of an `image` overlay.
    pub layer: Option<Layer>,
    /// ARGB.
    pub colour: u32,
    pub opacity: f32,
    /// Scanlines: pixels from one line to the next. Band: its height. Flare:
    /// its diameter.
    pub size: f32,
    /// Where a flare sits, 0 to 1 across and down.
    pub at: (f32, f32),
    /// Milliseconds a band takes to roll down, or a flare to pulse, or
    /// grain to change (0: still).
    pub period: f32,
    pub heavy: bool,
    /// Over the conversation only (`"on": "chat"`), not the whole window.
    pub chat: bool,
    /// LCD: a brief afterimage of the conversation when the channel changes.
    pub ghost: bool,
}

impl Overlay {
    pub fn moves(&self) -> bool {
        match self.kind {
            OverlayKind::Image => self.layer.as_ref().is_some_and(Layer::moves),
            OverlayKind::Band | OverlayKind::Flare | OverlayKind::Grain => self.period > 0.0,
            _ => false,
        }
    }
}

/// Frosted panes. A glass pane doesn't blur what's drawn behind it: it
/// draws a blurred copy of the window's art beneath it, aligned to where it sits,
/// and its ground over that at `opacity`: what's behind a pane is the
/// window's art, not other panes' content.
#[derive(Clone, Debug, PartialEq)]
pub struct Glass {
    pub surfaces: Vec<ArtSurface>,
    pub blur: f32,
    /// How much of the pane's own ground covers the art, 0 to 1.
    pub opacity: f32,
    /// A 1 px line inside the top and left edges, ARGB.
    pub highlight: Option<u32>,
    /// A shadow inside the edges.
    pub inset: Option<Shadow>,
    /// Logical pixels between the window's edge and its panes, and between
    /// them, where the window's art shows.
    pub gap: f32,
    /// The panes' corners when there's a gap.
    pub radius: f32,
    /// A crisp line around each pane, outside its inset: ARGB and width.
    pub rim: Option<(u32, f32)>,
}

closed! {
    /// The text a theme may shadow, outline or light.
    TextRole { Names = "names", Headings = "headings", Labels = "labels", Body = "body" }
}

/// How one role's text is drawn beyond its colour.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextLook {
    pub shadow: Option<Shadow>,
    /// A soft light around the letters: ARGB and its reach in pixels.
    pub glow: Option<(u32, f32)>,
    /// A line around the letters: its width and ARGB.
    pub outline: Option<(f32, u32)>,
    /// A light edge above and a dark one below, as if pressed.
    pub emboss: bool,
}

closed! {
    /// Particle presets.
    Preset { Bubbles = "bubbles", Sparkles = "sparkles", Dust = "dust", Scraps = "scraps" }
}

closed! {
    /// When particles fly.
    Trigger {
        Ambient = "ambient",
        MessageSent = "message.sent",
        ReactionAdded = "reaction.added",
        ThemeApplied = "theme.applied",
    }
}

closed! {
    /// Where particles fly from.
    Emitter {
        Composer = "composer",
        SendButton = "send-button",
        ApplyButton = "apply-button",
        Pointer = "pointer",
        Window = "window",
    }
}

closed! {
    /// Which side of the content particles fly on: `under` behind the
    /// conversation's messages and the message box, `over` above everything.
    Depth { Under = "under", Over = "over" }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Particles {
    pub preset: Preset,
    pub on: Trigger,
    /// Where they start.
    pub from: Emitter,
    /// Under the conversation's content, or over everything.
    pub z: Depth,
    /// ARGB, picked in turn.
    pub colours: Vec<u32>,
    /// A picture drawn instead of the preset's shape.
    pub sprite: Option<PathBuf>,
    /// How many fly on an event, or at most at once when ambient.
    pub count: u32,
    /// Ambient: how many start each second.
    pub rate: f32,
    /// Pixels across.
    pub size: f32,
    /// Milliseconds one lives.
    pub life: f32,
    pub heavy: bool,
}

closed! {
    /// Effects on the fixed event slots.
    EventEffect { Ripple = "ripple", Gloss = "gloss", Highlighter = "highlighter", Stamp = "stamp", Decrypt = "decrypt", None = "none" }
}

closed! {
    /// The event slots: a click on a button, the pointer on a button or a
    /// server, a channel chosen, a reaction added.
    EventSlot { Click = "click", Hover = "hover", Select = "select", Reaction = "reaction", Row = "row", NameHover = "name_hover" }
}

impl EventSlot {
    /// The effect each slot plays.
    pub fn effect(self) -> EventEffect {
        match self {
            Self::Click => EventEffect::Ripple,
            Self::Hover => EventEffect::Gloss,
            Self::Select => EventEffect::Highlighter,
            Self::Reaction => EventEffect::Stamp,
            Self::Row => EventEffect::Highlighter,
            Self::NameHover => EventEffect::Decrypt,
        }
    }
}

closed! {
    /// The composer's buttons a theme can draw a key under.
    KeySlot { Plus = "plus", Gif = "gif", Sticker = "sticker", Emoji = "emoji" }
}

closed! {
    /// Where foil shines.
    FoilSurface { Card = "card", Tile = "tile" }
}

closed! {
    /// How the conversation changes when another channel opens.
    TransitionKind { Fade = "fade", Dissolve = "dissolve" }
}

#[cfg(test)]
mod tests;
