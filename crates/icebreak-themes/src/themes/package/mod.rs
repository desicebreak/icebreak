//! `theme.toml`: what a theme says, read into named values.
//!
//! The file is TOML. Every layer is optional, so a theme can be one
//! colour or a full redesign. Layers at the top level apply to every variant;
//! a variant (`dark`, `light`) names its built-in base and may override any
//! layer for itself. [`Package::resolve`] turns one variant into [`Resolved`],
//! the values the interface applies, each already checked against its range,
//! so applying a theme never has to judge a value.
//!
//! Names Icebreak doesn't know are ignored and listed in [`Package::notes`], so
//! a theme written for a later Icebreak opens in this one without the parts it
//! can't draw.

use std::collections::BTreeMap;

use std::fmt;

use std::path::{Component, Path, PathBuf};

use serde_json::Value;

use super::{MANIFEST, PART_CONTRACTS, PARTS, THEME_API};

pub mod art;

/// The colours a theme sets: every colour of the window's
/// [`Theme`](crate::theme::Theme), by its name as `theme.toml` writes it
/// ([`Theme::TOKENS`](crate::theme::Theme::TOKENS)). A built-in base sets
/// each.
pub const COLOURS: &[&str] = crate::theme::Theme::TOKENS;

/// The most characters a theme's `description` holds.
pub const MAX_DESCRIPTION: usize = 300;

/// Colours only a theme sets, each following another until a
/// theme does: what it follows is [`follows`].
pub const EXTRA_COLOURS: [&str; 30] = [
    "accent-text",
    "on-tooltip",
    "selection",
    "focus-ring",
    "scrollbar",
    "scrollbar-track",
    "scrim",
    "menu",
    "menu-line",
    "composer",
    "placeholder",
    "mentioned",
    "mentioned-hover",
    "composer-focus",
    "row-selected",
    "pill",
    "toggle-off",
    "knob-off",
    "code",
    "embed",
    "members",
    "app-badge",
    "account",
    "actions",
    "actions-hover",
    "row-selected-text",
    "card-button",
    "card-button-hover",
    "card-button-icon",
    "mention-chip",
];

/// The colour an extra colour shows while a theme doesn't set it, for
/// checking text on it.
pub fn follows(token: &str) -> Option<&'static str> {
    Some(match token {
        "accent-text" | "focus-ring" => "accent",
        "on-tooltip" => "text",
        "menu" | "actions" => "raised",
        "actions-hover" => "hover",
        "composer" => "field",
        "menu-line" => "line",
        "placeholder" => "muted",
        "row-selected" => "active",
        "row-selected-text" => "text",
        "pill" => "text",
        "toggle-off" => "field",
        "knob-off" => "secondary",
        "code" => "panel",
        "embed" => "sidebar",
        "members" => "chat",
        "account" => "panel",
        "mention-chip" => "link",
        _ => return None,
    })
}

/// Warnings, destructive actions and the Block, Ban and Delete rows are drawn
/// in these, so no theme sets them.
pub const LOCKED_COLOURS: [&str; 3] = ["danger", "danger-hover", "on-danger"];

/// The colours that paint a whole surface and so take a gradient as well as a
/// colour. Wherever a plain colour is needed (a mix, a contrast check) the
/// gradient's first stop stands in.
pub const BRUSHES: [&str; 6] = ["rail", "sidebar", "chat", "panel", "raised", "accent"];

/// Each text colour and the surfaces it's drawn on, which it must stay
/// readable against.
pub const TEXT_ON: [(&str, &[&str]); 19] = [
    ("text", &SURFACES),
    ("secondary", &SURFACES),
    ("muted", &SURFACES),
    ("link", &SURFACES),
    ("accent-text", &SURFACES),
    ("on-accent", &["accent"]),
    ("text", &["raised"]),
    ("text", &["menu"]),
    ("text", &["composer"]),
    ("on-tooltip", &["tooltip"]),
    ("row-selected-text", &["row-selected"]),
    ("text", &["code"]),
    ("text", &["embed"]),
    ("text", &["members"]),
    ("text", &["account"]),
    ("secondary", &["account"]),
    ("muted", &["account"]),
    ("text", &["actions"]),
    ("mention-chip", &["chat"]),
];

/// The surfaces most text sits on.
const SURFACES: [&str; 4] = ["sidebar", "panel", "chat", "field"];

/// The contrast WCAG asks of body text.
pub const READABLE: f64 = 4.5;

/// The surfaces a theme shapes: corner radius, border and shadow. Names are
/// public API under `theme_api` 1; parts use the same names later.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Surface {
    /// Labelled buttons: primary, secondary, danger.
    Button,
    /// Text fields and search boxes.
    Field,
    /// The message box.
    Composer,
    /// Profile cards and other cards that float over the window.
    Card,
    /// Menus that open from a button or a right click.
    Menu,
    /// Popups with a dimmed backdrop.
    Dialog,
    /// The window's tooltip.
    Tooltip,
    /// Reactions, tags and other small pills.
    Chip,
    /// A message's hover and highlight.
    Message,
    /// Servers in the rail.
    RailIcon,
    /// Avatars everywhere: `radius` is a percentage of the avatar's size, 50
    /// for a circle and 0 for a square.
    Avatar,
    /// Cards in settings, such as the themes in Appearance.
    Tile,
    /// Code blocks: their outline.
    Code,
    /// Embeds: their outline.
    Embed,
    /// Switches: `radius` in pixels, 999 a pill as stock.
    Toggle,
    /// The bar of actions over a message under the pointer: quick
    /// reactions, Reply, Forward, More.
    Actions,
    /// The round buttons over a profile card's banner.
    CardButton,
    /// A message row's hover, mention and jump bands: `radius` and `inset`;
    /// and `stripe`, a tint on every other row of the lists it names.
    Row,
    /// Channel categories' and member groups' headings, as bars: `ground`,
    /// `text`, and the surface's corners, border and shadow.
    Label,
    /// The bar over the conversation, with the channel's name: `ground`,
    /// `text`, corners, border and shadow.
    Header,
    /// The sections of a profile card (its bio, dates, roles and what the
    /// person is doing) as boxes: `ground`, `bar` and `bar_text` for each
    /// section's title bar, and the box's corners, border and shadow.
    CardSection,
    /// The tiles on a call's stage: people, their cameras.
    Call,
    /// What shows a stream or a shared screen: its tile on the stage and
    /// the picture in picture over the window.
    Stream,
    /// Notes over the window and the conversation: a toast, the
    /// zoom level, the new messages and jump to present bars.
    Toast,
    /// The emoji, GIF and sticker pickers.
    Picker,
    /// Popouts from the header and the title bar: pins, threads, the
    /// topic, adding people, the inbox.
    Popout,
    /// Scrollbars: the thumb's `radius`, and its `width` at rest and
    /// `hover_width` under the pointer.
    Scrollbar,
}

impl Surface {
    pub const ALL: [Self; 27] = [
        Self::Button,
        Self::Field,
        Self::Composer,
        Self::Card,
        Self::Menu,
        Self::Dialog,
        Self::Tooltip,
        Self::Chip,
        Self::Message,
        Self::RailIcon,
        Self::Avatar,
        Self::Tile,
        Self::Code,
        Self::Embed,
        Self::Toggle,
        Self::Actions,
        Self::Row,
        Self::CardButton,
        Self::Label,
        Self::Header,
        Self::CardSection,
        Self::Call,
        Self::Stream,
        Self::Toast,
        Self::Picker,
        Self::Popout,
        Self::Scrollbar,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Button => "button",
            Self::Field => "field",
            Self::Composer => "composer",
            Self::Card => "card",
            Self::Menu => "menu",
            Self::Dialog => "dialog",
            Self::Tooltip => "tooltip",
            Self::Chip => "chip",
            Self::Message => "message",
            Self::RailIcon => "rail-icon",
            Self::Avatar => "avatar",
            Self::Tile => "tile",
            Self::Code => "code",
            Self::Embed => "embed",
            Self::Toggle => "toggle",
            Self::Actions => "actions",
            Self::Row => "row",
            Self::CardButton => "card-button",
            Self::Label => "label",
            Self::Header => "header",
            Self::CardSection => "card_section",
            Self::Call => "call",
            Self::Stream => "stream",
            Self::Toast => "toast",
            Self::Picker => "picker",
            Self::Popout => "popout",
            Self::Scrollbar => "scrollbar",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        let name = if name == "card-section" {
            "card_section"
        } else {
            name
        };
        Self::ALL.into_iter().find(|surface| surface.name() == name)
    }

    /// Whether it's a surface a theme gives its own ground and text.
    pub fn framed(self) -> bool {
        matches!(self, Self::Label | Self::Header | Self::CardSection)
    }

    /// The largest radius it takes: a percentage for avatars, pixels for the
    /// rest, where 999 is a pill.
    fn max_radius(self) -> f32 {
        match self {
            Self::Avatar => 50.0,
            _ => 999.0,
        }
    }
}

/// The kinds of text a theme sets a typeface and size for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Role {
    /// Messages and nearly everything else.
    Body,
    /// Page titles, section headings, channel and server names.
    Headings,
    /// People's names on messages, in the member list and on profiles.
    Names,
    /// Code blocks and inline code.
    Code,
    /// Small capital labels over groups, such as THEME in Appearance.
    Labels,
    /// The small fixed text: reply previews, member status lines and the
    /// text rail's lines.
    Small,
    /// Messages' times.
    Time,
}

impl Role {
    pub const ALL: [Self; 7] = [
        Self::Body,
        Self::Headings,
        Self::Names,
        Self::Code,
        Self::Labels,
        Self::Small,
        Self::Time,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Body => "body",
            Self::Headings => "headings",
            Self::Names => "names",
            Self::Code => "code",
            Self::Labels => "labels",
            Self::Small => "small",
            Self::Time => "time",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|role| role.name() == name)
    }

    /// The sizes it takes, in logical pixels.
    fn sizes(self) -> (f32, f32) {
        match self {
            Self::Body => (12.0, 20.0),
            Self::Headings => (12.0, 32.0),
            Self::Names => (12.0, 24.0),
            Self::Code => (11.0, 20.0),
            Self::Labels => (10.0, 16.0),
            Self::Small | Self::Time => (9.0, 16.0),
        }
    }
}

/// A named curve from the fixed set a theme picks from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Curve {
    Linear,
    Ease,
    EaseIn,
    #[default]
    EaseOut,
    EaseInOut,
    /// Overshoots a little and settles: ease-out-back.
    Spring,
    Bounce,
    Elastic,
}

impl Curve {
    pub const ALL: [Self; 8] = [
        Self::Linear,
        Self::Ease,
        Self::EaseIn,
        Self::EaseOut,
        Self::EaseInOut,
        Self::Spring,
        Self::Bounce,
        Self::Elastic,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Linear => "linear",
            Self::Ease => "ease",
            Self::EaseIn => "ease-in",
            Self::EaseOut => "ease-out",
            Self::EaseInOut => "ease-in-out",
            Self::Spring => "spring",
            Self::Bounce => "bounce",
            Self::Elastic => "elastic",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|curve| curve.name() == name)
    }

    /// Its index in [`Self::ALL`], for an interface that keeps curves as
    /// numbers.
    pub fn index(self) -> i32 {
        Self::ALL
            .iter()
            .position(|curve| *curve == self)
            .unwrap_or(0) as i32
    }
}

/// What hovering a button, a server or a row does, from a fixed set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hover {
    /// Only the colour changes, as stock.
    #[default]
    Fade,
    None,
    /// Rises two pixels.
    Lift,
    /// A soft halo in the accent colour.
    Glow,
    /// Grows by 4%.
    Scale,
}

macro_rules! bail {
    ($($arg:tt)*) => { return Err(Error(format!($($arg)*))) };
}

mod export;
mod hover;
mod read_animations;
mod read_colours;
mod slug;
mod spacing;

pub use export::*;
pub use hover::*;
use read_animations::*;
pub(super) use read_colours::*;
pub use slug::*;
pub use spacing::*;

#[cfg(test)]
mod tests;
