use super::*;

impl Spacing {
    /// Each value's name in `theme.toml`, its range, and where it is.
    pub(super) const FIELDS: [(&'static str, f32, f32); 8] = [
        ("message_gap", 0.0, 16.0),
        ("message_group_gap", 0.0, 40.0),
        ("channel_row_height", 24.0, 48.0),
        ("member_row_height", 32.0, 56.0),
        ("avatar_size", 24.0, 56.0),
        ("chat_padding", 4.0, 48.0),
        ("sidebar_width", 200.0, 420.0),
        ("members_width", 200.0, 400.0),
    ];

    pub(super) fn slot(&mut self, name: &str) -> Option<&mut Option<f32>> {
        Some(match name {
            "message_gap" => &mut self.message_gap,
            "message_group_gap" => &mut self.message_group_gap,
            "channel_row_height" => &mut self.channel_row_height,
            "member_row_height" => &mut self.member_row_height,
            "avatar_size" => &mut self.avatar_size,
            "chat_padding" => &mut self.chat_padding,
            "sidebar_width" => &mut self.sidebar_width,
            "members_width" => &mut self.members_width,
            _ => return None,
        })
    }

    /// A density's values, which named values in the same theme override.
    pub(super) fn density(name: &str) -> Option<Self> {
        match name {
            "compact" => Some(Self {
                message_gap: Some(0.0),
                message_group_gap: Some(6.0),
                channel_row_height: Some(26.0),
                member_row_height: Some(34.0),
                avatar_size: Some(32.0),
                chat_padding: Some(10.0),
                ..Self::default()
            }),
            "default" => Some(Self::default()),
            "roomy" => Some(Self {
                message_gap: Some(4.0),
                message_group_gap: Some(24.0),
                channel_row_height: Some(36.0),
                member_row_height: Some(48.0),
                avatar_size: Some(44.0),
                chat_padding: Some(24.0),
                ..Self::default()
            }),
            _ => None,
        }
    }
}

/// Motion: durations, the curve things move on, and what hovering, pressing,
/// opening and closing do.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Motion {
    /// Milliseconds a hover's colour change takes; stock is 120.
    pub quick: Option<f32>,
    /// Milliseconds a popup takes to open or close; stock is 100.
    pub popup: Option<f32>,
    pub curve: Option<Curve>,
    pub hover: Option<Hover>,
    pub press: Option<Press>,
    pub open: Option<Transition>,
    /// How it closes: the opening played backwards (`reverse`, stock), or at
    /// once (`none`).
    pub close: Option<Close>,
    /// Milliseconds a hover takes to come and to go, apart; each follows
    /// `quick` when left out.
    pub hover_in: Option<f32>,
    pub hover_out: Option<f32>,
    /// What the theme's motion does while Icebreak shows but another window
    /// has the focus; `slow` when left out.
    pub unfocused: Option<Unfocused>,
}

/// What a theme's always-on motion does while the window shows but isn't
/// focused. Hidden, nothing moves whatever this says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Unfocused {
    /// As focused.
    Full,
    /// At most 15 frames a second.
    #[default]
    Slow,
    /// Held where it is, and goes on from there with the focus.
    Still,
}

impl Unfocused {
    pub const ALL: [Self; 3] = [Self::Full, Self::Slow, Self::Still];

    pub fn name(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Slow => "slow",
            Self::Still => "still",
        }
    }
}

/// How a popup closes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Close {
    #[default]
    Reverse,
    None,
}

impl Close {
    pub const ALL: [Self; 2] = [Self::Reverse, Self::None];

    pub fn name(self) -> &'static str {
        match self {
            Self::Reverse => "reverse",
            Self::None => "none",
        }
    }
}

/// A declared animation: a property of a slot, moving through values.
#[derive(Clone, Debug, PartialEq)]
pub struct Animation {
    pub slot: Slot,
    pub property: Property,
    /// Numbers for opacity, offsets, scale and rotation; ARGB for colours.
    pub values: Vec<f32>,
    pub colours: Vec<u32>,
    /// Milliseconds for one pass through the values.
    pub period: f32,
    /// Jumps between values instead of moving: the number of steps a pass
    /// takes, as CSS's `steps()`.
    pub steps: Option<u32>,
    pub easing: Curve,
    pub repeat: Repeat,
    /// Milliseconds before it starts.
    pub delay: f32,
    /// Costly enough to stay still in Balanced, as a whole-window flicker is.
    pub heavy: bool,
    /// A `cubic-bezier(x1, y1, x2, y2)` easing, which then stands in for
    /// `easing`.
    pub bezier: Option<[f32; 4]>,
    /// `rail.icon`: milliseconds each server runs behind the one above it.
    pub phase: f32,
}

/// One text slot's effect.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextEffect {
    pub slot: TextSlot,
    pub effect: Effect,
    /// Milliseconds the effect takes for the whole text.
    pub duration: f32,
}

/// One variant of a theme, every layer applied over its base: what the
/// interface shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Resolved {
    pub dark: bool,
    /// The built-in theme whose colours stand in for those this one doesn't
    /// set.
    pub base: String,
    /// Colours and gradients over the base, by their name in [`COLOURS`] or
    /// [`EXTRA_COLOURS`].
    pub colours: Vec<(&'static str, Paint)>,
    pub shapes: BTreeMap<Surface, Shape>,
    /// Every other corner by its stock size: small, medium, large.
    pub radii: [Option<f32>; 3],
    /// Every other shadow: unset, none at all, or one shadow for all.
    pub shadows: Option<Option<Shadow>>,
    pub types: BTreeMap<Role, Type>,
    pub spacing: Spacing,
    pub motion: Motion,
    pub animations: Vec<Animation>,
    pub effects: Vec<TextEffect>,
    /// Pictures, overlays, glass, text light, particles and event effects.
    pub art: art::Art,
    /// Sounds by the slot they play in: [`super::media`].
    pub sounds: BTreeMap<super::super::media::SoundSlot, super::super::media::SoundChoice>,
    /// Replaced icons by their name in `ui/icons/`.
    pub icons: BTreeMap<&'static str, super::super::media::IconChoice>,
    /// Where the panes sit and how messages are laid out.
    pub layout: super::super::layout::Layout,
    /// How people's pictures, names and profiles are drawn, when the person
    /// lets the theme: [`super::content`].
    pub content: super::super::content::Content,
    /// The words and marks around the window: [`super::chrome`].
    pub chrome: super::super::chrome::Chrome,
    /// How much of the desktop shows through the window, and how it's
    /// blurred or frosted: [`super::window`]. None leaves it solid.
    pub window: Option<super::super::window::Window>,
}

impl Resolved {
    /// The paint a colour token has here, if the theme sets it.
    pub fn paint(&self, token: &str) -> Option<&Paint> {
        self.colours
            .iter()
            .find(|(name, _)| *name == token)
            .map(|(_, paint)| paint)
    }

    /// Every font file it names, once each.
    pub fn fonts(&self) -> Vec<&Path> {
        let mut fonts: Vec<&Path> = Vec::new();
        for kind in self.types.values() {
            if let Some(font) = &kind.font
                && !fonts.contains(&font.as_path())
            {
                fonts.push(font);
            }
        }
        for font in self.layout.names.iter().flat_map(|names| &names.fonts) {
            if !fonts.contains(&font.as_path()) {
                fonts.push(font);
            }
        }
        fonts
    }
}

/// Light or dark: which variant of a theme shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Dark,
    Light,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
        }
    }
}

/// Why a `theme.toml` can't be used, as one sentence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

/// A theme as its `theme.toml` describes it.
#[derive(Clone, Debug, PartialEq)]
pub struct Package {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub authors: Vec<String>,
    /// An SPDX expression, such as `OFL-1.1 AND CC-BY-4.0`.
    pub license: Option<String>,
    /// The repository it's published from.
    pub source: Option<String>,
    /// The repository of a theme this one remixes, credited on its page.
    pub based_on: Option<String>,
    pub min_icebreak: Option<String>,
    /// Screenshots for its listing and the gallery, relative to the folder.
    pub preview: Vec<PathBuf>,
    /// A small picture for lists, relative to the folder.
    pub icon: Option<PathBuf>,
    /// The variants it ships: one or both.
    pub dark: Option<Value>,
    pub light: Option<Value>,
    /// The layers every variant shares.
    pub(super) shared: Value,
    /// What Icebreak ignored, each as a sentence for the theme's page.
    pub notes: Vec<String>,
    /// What the person can switch, choose or slide in it:
    /// [`super::options`]. A theme with ransom names offers one more,
    /// [`super::options::RANSOM`], unless it declares its own.
    pub options: Vec<super::super::options::ThemeOption>,
}

/// The top-level keys of `theme.toml`.
pub(super) const TOP_KEYS: [&str; 17] = [
    "theme_api",
    "id",
    "name",
    "version",
    "description",
    "authors",
    "license",
    "source",
    "based_on",
    "min_icebreak",
    "preview",
    "icon",
    "variants",
    "$schema",
    "parts",
    "options",
    "sets",
];

/// The layers, at the top level or in a variant.
pub(super) const LAYER_KEYS: [&str; 14] = [
    "art",
    "chrome",
    "content",
    "layout",
    "colours",
    "shape",
    "type",
    "spacing",
    "motion",
    "animations",
    "effects",
    "sounds",
    "icons",
    "window",
];

/// A layer older themes may carry that Icebreak no longer draws: custom
/// mouse cursors. It's noted, not refused, so those themes still install.
pub(super) const RETIRED_KEYS: [&str; 1] = ["cursors"];

/// The note for a retired layer at `place` (`cursors`, or
/// `variants.dark.cursors`).
pub(super) fn retired_note(place: &str) -> String {
    format!(
        "\"{place}\": Icebreak doesn't use custom cursors; the system's cursor shows, and the theme's cursor files aren't installed"
    )
}

/// The most authors a theme names, and the longest one.
pub const MAX_AUTHORS: usize = 8;

pub const MAX_AUTHOR: usize = 64;

/// The longest licence, source or `based_on` a theme gives.
pub const MAX_SHORT_FIELD: usize = 200;

/// Refuses text a theme wants shown that holds a character
/// [`super::refused_char`] names, so the review can't show a name turned
/// around, split over lines or hiding part of itself.
pub(crate) fn plain(field: &str, text: &str) -> Result<(), Error> {
    if let Some(c) = text.chars().find(|c| super::super::refused_char(*c)) {
        bail!(
            "\"{field}\" holds U+{:04X}, a control, line-break or text-direction character; take it out",
            u32::from(c)
        );
    }
    Ok(())
}

/// At most [`MAX_AUTHORS`] names of 1 to [`MAX_AUTHOR`] characters each,
/// every one [`plain`].
pub(super) fn check_authors(authors: &[String]) -> Result<(), Error> {
    if authors.len() > MAX_AUTHORS {
        bail!("\"authors\" names at most {MAX_AUTHORS} people");
    }
    for author in authors {
        if author.trim().is_empty() || author.chars().count() > MAX_AUTHOR {
            bail!("each of \"authors\" is 1 to {MAX_AUTHOR} characters");
        }
        plain("authors", author)?;
    }
    Ok(())
}

/// The most previews a theme lists.
pub const MAX_PREVIEWS: usize = 6;

/// The most declared animations a variant runs.
pub const MAX_ANIMATIONS: usize = 16;
