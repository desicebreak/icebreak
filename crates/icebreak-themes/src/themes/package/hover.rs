use super::*;

impl Hover {
    pub const ALL: [Self; 5] = [Self::Fade, Self::None, Self::Lift, Self::Glow, Self::Scale];

    pub fn name(self) -> &'static str {
        match self {
            Self::Fade => "fade",
            Self::None => "none",
            Self::Lift => "lift",
            Self::Glow => "glow",
            Self::Scale => "scale",
        }
    }

    pub fn index(self) -> i32 {
        Self::ALL
            .iter()
            .position(|hover| *hover == self)
            .unwrap_or(0) as i32
    }
}

/// What pressing does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Press {
    #[default]
    None,
    /// Shrinks to 96% while held.
    Scale,
    /// Moves a pixel down while held.
    Sink,
}

impl Press {
    pub const ALL: [Self; 3] = [Self::None, Self::Scale, Self::Sink];

    pub fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Scale => "scale",
            Self::Sink => "sink",
        }
    }

    pub fn index(self) -> i32 {
        Self::ALL
            .iter()
            .position(|press| *press == self)
            .unwrap_or(0) as i32
    }
}

/// How a popup, menu or card opens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Transition {
    /// Grows from 80% as it fades in, as stock.
    #[default]
    Grow,
    /// Shows at once.
    None,
    /// Only fades in.
    Fade,
    /// Grows from 95% as it fades in: a gentler grow.
    Zoom,
    /// Grows past its size and settles back, on a spring.
    Pop,
}

impl Transition {
    pub const ALL: [Self; 5] = [Self::Grow, Self::None, Self::Fade, Self::Zoom, Self::Pop];

    pub fn name(self) -> &'static str {
        match self {
            Self::Grow => "grow",
            Self::None => "none",
            Self::Fade => "fade",
            Self::Zoom => "zoom",
            Self::Pop => "pop",
        }
    }

    pub fn index(self) -> i32 {
        Self::ALL
            .iter()
            .position(|transition| *transition == self)
            .unwrap_or(0) as i32
    }
}

/// Where a declared animation plays. Each is one place Icebreak draws, with
/// the properties it lets move.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Slot {
    /// A layer over the whole window that takes no input: `tint` and
    /// `opacity`, for a flicker, a scanline glow or a vignette pulse.
    Window,
    /// The accent colour itself: `colour`.
    Accent,
    /// The home button at the top of the rail.
    Home,
    /// The pill beside a server or channel with unread messages.
    Unread,
    /// The red count of mentions.
    Mention,
    /// The dots of someone typing.
    Typing,
    /// The open conversation's name in its header.
    ChannelName,
    /// The server's name above its channels.
    ServerName,
    /// The name on a profile card.
    ProfileName,
    /// Your own avatar in the account panel.
    OwnAvatar,
    /// Every server in the rail, each `phase` milliseconds behind the one
    /// above it.
    RailIcon,
}

impl Slot {
    pub const ALL: [Self; 11] = [
        Self::Window,
        Self::Accent,
        Self::Home,
        Self::Unread,
        Self::Mention,
        Self::Typing,
        Self::ChannelName,
        Self::ServerName,
        Self::ProfileName,
        Self::OwnAvatar,
        Self::RailIcon,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Window => "window",
            Self::Accent => "accent",
            Self::Home => "home",
            Self::Unread => "unread",
            Self::Mention => "mention",
            Self::Typing => "typing",
            Self::ChannelName => "channel.name",
            Self::ServerName => "server.name",
            Self::ProfileName => "profile.name",
            Self::OwnAvatar => "own.avatar",
            Self::RailIcon => "rail.icon",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|slot| slot.name() == name)
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|slot| *slot == self).unwrap_or(0)
    }

    /// The properties an animation may move here.
    pub fn properties(self) -> &'static [Property] {
        match self {
            Self::Window => &[Property::Opacity, Property::Tint],
            Self::Accent => &[Property::Colour],
            _ => &[
                Property::Opacity,
                Property::X,
                Property::Y,
                Property::Scale,
                Property::Rotation,
            ],
        }
    }
}

/// What a declared animation moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Property {
    /// 0 to 1.
    Opacity,
    /// An offset in logical pixels, -24 to 24.
    X,
    Y,
    /// 0.5 to 1.5.
    Scale,
    /// Degrees, -360 to 360: a record spins with [0, 360].
    Rotation,
    /// A colour laid over the slot, alpha included.
    Tint,
    /// The slot's colour.
    Colour,
}

impl Property {
    pub const ALL: [Self; 7] = [
        Self::Opacity,
        Self::X,
        Self::Y,
        Self::Scale,
        Self::Rotation,
        Self::Tint,
        Self::Colour,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Opacity => "opacity",
            Self::X => "x",
            Self::Y => "y",
            Self::Scale => "scale",
            Self::Rotation => "rotation",
            Self::Tint => "tint",
            Self::Colour => "colour",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|property| property.name() == name)
    }

    pub fn is_colour(self) -> bool {
        matches!(self, Self::Tint | Self::Colour)
    }

    /// The numbers it takes.
    pub(super) fn range(self) -> (f32, f32) {
        match self {
            Self::Opacity => (0.0, 1.0),
            Self::X | Self::Y => (-24.0, 24.0),
            Self::Scale => (0.5, 1.5),
            Self::Rotation => (-360.0, 360.0),
            Self::Tint | Self::Colour => (0.0, 0.0),
        }
    }
}

/// Text that a built-in effect can play on when it changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TextSlot {
    ChannelName,
    ServerName,
    ProfileName,
    /// The title of a settings page.
    SettingsTitle,
    /// The welcome at the start of a conversation.
    Welcome,
}

impl TextSlot {
    pub const ALL: [Self; 5] = [
        Self::ChannelName,
        Self::ServerName,
        Self::ProfileName,
        Self::SettingsTitle,
        Self::Welcome,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::ChannelName => "channel.name",
            Self::ServerName => "server.name",
            Self::ProfileName => "profile.name",
            Self::SettingsTitle => "settings.title",
            Self::Welcome => "welcome",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|slot| slot.name() == name)
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|slot| *slot == self).unwrap_or(0)
    }
}

/// A built-in text effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Letters scramble and settle from left to right.
    Decrypt,
    /// Letters appear one at a time, behind a cursor.
    Typewriter,
}

impl Effect {
    pub fn name(self) -> &'static str {
        match self {
            Self::Decrypt => "decrypt",
            Self::Typewriter => "typewriter",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        [Self::Decrypt, Self::Typewriter]
            .into_iter()
            .find(|effect| effect.name() == name)
    }
}

/// How a declared animation repeats.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Repeat {
    #[default]
    Loop,
    /// Forward, then back.
    Alternate,
    /// Once, when the theme is applied or the slot appears.
    Once,
}

/// A colour, or a gradient where the token paints a surface.
#[derive(Clone, Debug, PartialEq)]
pub enum Paint {
    /// ARGB.
    Colour(u32),
    /// An angle in degrees, as CSS measures it (0 points up, 90 right), and
    /// stops of ARGB at 0 to 1.
    Linear { angle: f32, stops: Vec<(u32, f32)> },
}

impl Paint {
    /// The colour that stands in for it where a single one is needed.
    pub fn solid(&self) -> u32 {
        match self {
            Self::Colour(colour) => *colour,
            Self::Linear { stops, .. } => stops.first().map_or(0, |stop| stop.0),
        }
    }

    /// Every colour it shows, for checking text on it.
    pub fn colours(&self) -> Vec<u32> {
        match self {
            Self::Colour(colour) => vec![*colour],
            Self::Linear { stops, .. } => stops.iter().map(|stop| stop.0).collect(),
        }
    }
}

/// A surface's shape, each value in its range.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape {
    pub radius: Option<f32>,
    pub border: Option<f32>,
    /// ARGB.
    pub border_colour: Option<u32>,
    pub shadow: Option<Shadow>,
    /// `row` only: pixels a band keeps from the column's sides and from the
    /// row's top and bottom.
    pub inset: Option<(f32, f32)>,
    /// `card` only: pixels kept above a profile card's banner, for chrome
    /// such as a title bar drawn by the card's art.
    pub inset_top: Option<f32>,
    /// `scrollbar` only: the thumb's width at rest and under the pointer.
    pub width: Option<f32>,
    pub hover_width: Option<f32>,
    /// `label`, `header` and `card_section`: the surface's own ground, a
    /// colour or a gradient, and the text on it, ARGB.
    pub ground: Option<Paint>,
    pub text: Option<u32>,
    /// `card_section`: each section's title bar, and its text.
    pub bar: Option<Paint>,
    pub bar_text: Option<u32>,
    /// `row`: a tint on every other row.
    pub stripe: Option<Stripe>,
    /// `label` and `card_section`: their words in `lower` or `upper` case
    /// (1 and 2), or as written.
    pub case: Option<u8>,
}

/// Every other row of a list tinted, as a ledger's or a zebra's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stripe {
    /// ARGB.
    pub colour: u32,
    pub channels: bool,
    pub members: bool,
    pub messages: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub blur: f32,
    pub x: f32,
    pub y: f32,
    /// ARGB.
    pub colour: u32,
}

/// One role's type.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Type {
    /// A font file in the theme's folder, relative to it.
    pub font: Option<PathBuf>,
    pub size: Option<f32>,
    pub weight: Option<i32>,
    pub letter_spacing: Option<f32>,
    /// Headings only: drawn in capitals.
    pub uppercase: Option<bool>,
    /// Headings only: the open conversation's and the server's names, and
    /// page and dialog titles, apart from other headings.
    pub header_size: Option<f32>,
    pub title_size: Option<f32>,
}

/// Gaps, paddings and sizes, each in logical pixels and in its range.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spacing {
    pub message_gap: Option<f32>,
    pub message_group_gap: Option<f32>,
    pub channel_row_height: Option<f32>,
    pub member_row_height: Option<f32>,
    pub avatar_size: Option<f32>,
    pub chat_padding: Option<f32>,
    pub sidebar_width: Option<f32>,
    pub members_width: Option<f32>,
}
