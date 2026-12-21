//! A theme's `content`: how it draws what people bring — their pictures,
//! avatars, names, profiles, embeds and activity — rather than Icebreak's own
//! surfaces.
//!
//! It only shows when the person lets it: Settings → Themes → *Let the theme
//! style people's profiles and media*, off unless turned on, for each theme.
//! Off, everyone's pictures, colours and cosmetics show as they made them.
//!
//! Every field picks from a closed list, and `keep` (or leaving it out) draws
//! the thing as stock. Pictures are recoloured once, as they're handed to the
//! interface, never per frame; text keeps 4.5:1 against what it's on.

use serde_json::Value;

use super::layout::closed;

use super::package::{Error, Role, colour_at, named, number, object};

closed! {
    /// The shape every avatar is cut to.
    AvatarShape { Keep => "keep", Circle => "circle", Square => "square", Rounded => "rounded" }
}

closed! {
    /// Something people wear that a theme may leave out.
    Shown { Keep => "keep", Hide => "hide" }
}

closed! {
    /// People's own colours, or the theme's.
    Follow { Keep => "keep", Theme => "theme" }
}

closed! {
    /// How role colours on names show.
    NameColours {
        /// As the server gave them.
        Keep => "keep",
        /// Every name in the theme's name colour.
        Theme => "theme",
        /// Each keeps its hue, with its saturation and lightness pulled into
        /// the theme's range and its contrast forced.
        Clamp => "clamp",
        /// Each person's name in a colour of the theme's `palette`, picked
        /// from who they are, as a chat terminal colours nicks.
        Palette => "palette",
    }
}

closed! {
    /// How nameplates behind names show.
    Nameplates { Keep => "keep", Hide => "hide", Tint => "tint" }
}

mod read_dither;

pub use read_dither::*;

/// How people's pictures are drawn: avatars, server icons, emoji pictures,
/// stickers, attachments, embed thumbnails, link previews and GIFs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Media {
    #[default]
    Normal,
    /// Luminance mapped from `dark` to `light`, as a two-ink print. ARGB.
    Duotone { dark: u32, light: u32 },
    /// Washed towards `colour` by `amount` (0–1).
    Tint { colour: u32, amount: f32 },
    /// Greys.
    Mono,
    /// Drawn in a few of the theme's colours by brightness, with an ordered
    /// (Bayer) pattern standing in for the tones between them, as an old
    /// screen draws a picture.
    Dither(Dither),
}

impl Media {
    pub fn name(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Duotone { .. } => "duotone",
            Self::Tint { .. } => "tint",
            Self::Mono => "mono",
            Self::Dither(_) => "dither",
        }
    }
}

/// The most colours a dither palette holds.
pub const MAX_DITHER: usize = 8;

/// `media`'s `dither`: a palette of 2 to 8 colours, darkest first, the
/// pattern's size and how many pixels each of its cells covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dither {
    /// ARGB, from dark to light; the first `len` of them.
    pub palette: [u32; MAX_DITHER],
    pub len: u8,
    /// The Bayer matrix's side: 2, 4 or 8.
    pub matrix: u8,
    /// Pixels a cell of the pattern covers across and down (1–4), for a
    /// coarser grain.
    pub scale: u8,
}

impl Dither {
    /// The palette's colours, dark to light.
    pub fn palette(&self) -> &[u32] {
        &self.palette[..usize::from(self.len)]
    }

    /// Whether a picture this size takes the pattern; a smaller one, such
    /// as an emoji, takes the palette as a gradient, which the pattern
    /// would only turn to noise.
    pub fn patterned(width: u32, height: u32) -> bool {
        width.max(height) > DITHER_SMALLEST
    }
}

/// The largest side of a picture drawn as a gradient rather than dithered.
pub const DITHER_SMALLEST: u32 = 64;

/// `content.avatars`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Avatars {
    pub shape: AvatarShape,
    /// Corner radius in pixels for `rounded` (0–24).
    pub radius: f32,
    pub decorations: Shown,
    /// A ring in the theme's colour around every avatar, in place of
    /// decorations: ARGB and width in pixels (1–4).
    pub ring: Option<(u32, f32)>,
    /// `mode: "initial"`: the person's first letter beside their messages
    /// in place of their picture, as an illuminated initial.
    pub initials: Option<Initials>,
}

/// An illuminated initial: a person's first letter, drawn in one of the
/// theme's faces, in place of their avatar beside messages. A name that
/// starts with a letter without case, such as CJK or an emoji, keeps its
/// picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Initials {
    /// The type role whose face draws it, such as a blackletter `headings`.
    pub font: Role,
    /// The letter's colour, ARGB; the theme's `accent-text` when not set.
    pub colour: Option<u32>,
    /// Its size against the avatar's, 0.4–1.2.
    pub size: f32,
    /// A ground under it, ARGB; none when not set.
    pub ground: Option<u32>,
    /// An outline round it, ARGB and pixels (1–4).
    pub border: Option<(u32, f32)>,
    /// The picture shows while the pointer is on the message.
    pub reveal: bool,
    /// The member list draws initials too.
    pub members: bool,
}

impl Default for Initials {
    fn default() -> Self {
        Self {
            font: Role::Headings,
            colour: None,
            size: 0.8,
            ground: None,
            border: None,
            reveal: true,
            members: false,
        }
    }
}

/// The letter an illuminated initial shows for a display name: its first
/// character, as a capital, when it's a letter with case (Latin, Greek,
/// Cyrillic and the like); none otherwise, and the picture shows.
pub fn initial_letter(name: &str) -> Option<String> {
    let first = name.trim_start().chars().next()?;
    (first.is_alphabetic() && (first.is_uppercase() || first.is_lowercase()))
        .then(|| first.to_uppercase().collect())
}

/// `content.names`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Names {
    pub colours: NameColours,
    /// The colour `theme` draws every name in, ARGB; the theme's `text`
    /// when not set.
    pub colour: Option<u32>,
    /// `clamp`'s saturation and lightness ranges, 0–1 each; see
    /// [`Names::clamp_ranges`] for when they're not set.
    pub saturation: Option<(f32, f32)>,
    pub lightness: Option<(f32, f32)>,
    /// Display name styles (fonts, gradients, glow) and ransom names.
    pub styles: Follow,
    pub nameplates: Nameplates,
    /// `palette`'s colours, ARGB, the first `palette_len` of them.
    pub palette: [u32; MAX_PALETTE],
    pub palette_len: u8,
}

/// The most colours a names palette holds.
pub const MAX_PALETTE: usize = 8;

impl Names {
    /// The palette's colours.
    pub fn palette(&self) -> &[u32] {
        &self.palette[..usize::from(self.palette_len)]
    }

    /// The palette's colour for someone, from their id, the same each time.
    pub fn palette_colour(&self, id: &str) -> Option<u32> {
        let palette = self.palette();
        if palette.is_empty() {
            return None;
        }
        // FNV-1a: steady across runs and machines, unlike the std hasher.
        let mut hash: u32 = 0x811c_9dc5;
        for byte in id.bytes() {
            hash ^= u32::from(byte);
            hash = hash.wrapping_mul(0x0100_0193);
        }
        Some(palette[hash as usize % palette.len()])
    }

    /// Saturation and lightness `clamp` holds colours in: the theme's, or
    /// muted mid tones that read on its ground.
    pub fn clamp_ranges(&self, dark: bool) -> ((f32, f32), (f32, f32)) {
        (
            self.saturation.unwrap_or((0.2, 0.65)),
            self.lightness
                .unwrap_or(if dark { (0.6, 0.82) } else { (0.22, 0.42) }),
        )
    }
}

/// `content.profiles`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Profiles {
    /// Profile themes: Nitro colours and the banner colour. `theme` puts the
    /// card on the theme's own card surface and art; a banner picture still
    /// shows, recoloured as `media` says.
    pub themes: Follow,
    pub effects: Shown,
}

/// What a theme does to people's content; stock when default.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Content {
    pub media: Media,
    pub avatars: Avatars,
    pub names: Names,
    pub profiles: Profiles,
    /// The embed colour bar and the links in embeds.
    pub embeds: Follow,
    /// Activity and game tiles, and the LIVE pill.
    pub activity: Follow,
}

impl Content {
    /// Whether it changes anything at all.
    #[cfg(test)]
    pub fn is_stock(&self) -> bool {
        *self == Self::default()
    }

    /// What it changes, as the cost line lists it: `content (if allowed):
    /// duotone pictures, square avatars, theme name colours`.
    pub fn summary(&self) -> Option<String> {
        self.phrase()
            .map(|phrase| format!("content (if allowed): {phrase}"))
    }

    /// What it changes, as a list in words: `duotone pictures, square
    /// avatars`; none when it changes nothing.
    pub fn phrase(&self) -> Option<String> {
        let mut parts: Vec<String> = Vec::new();
        if self.media != Media::Normal {
            parts.push(format!("{} pictures", self.media.name()));
        }
        if self.avatars.shape != AvatarShape::Keep {
            parts.push(format!("{} avatars", self.avatars.shape.name()));
        }
        if self.avatars.initials.is_some() {
            parts.push("illuminated initials".into());
        }
        if self.avatars.ring.is_some() {
            parts.push("avatar rings".into());
        } else if self.avatars.decorations == Shown::Hide {
            parts.push("no decorations".into());
        }
        if self.names.colours != NameColours::Keep {
            parts.push(format!("{} name colours", self.names.colours.name()));
        }
        if self.names.styles == Follow::Theme {
            parts.push("theme name styles".into());
        }
        if self.names.nameplates != Nameplates::Keep {
            parts.push(format!("nameplates {}", self.names.nameplates.name()));
        }
        if self.profiles.themes == Follow::Theme {
            parts.push("theme profile cards".into());
        }
        if self.profiles.effects == Shown::Hide {
            parts.push("no profile effects".into());
        }
        if self.embeds == Follow::Theme {
            parts.push("theme embeds".into());
        }
        if self.activity == Follow::Theme {
            parts.push("theme activity".into());
        }
        (!parts.is_empty()).then(|| parts.join(", "))
    }
}

pub(super) fn read_content(
    value: &Value,
    place: &str,
    content: &mut Content,
    notes: &mut Vec<String>,
) -> Result<(), Error> {
    for (key, value) in object(value, place)? {
        let here = format!("{place}.{key}");
        match key.as_str() {
            "media" => content.media = read_media(value, &here)?,
            "avatars" => read_avatars(value, &here, &mut content.avatars, notes)?,
            "names" => read_names(value, &here, &mut content.names, notes)?,
            "profiles" => {
                for (key, value) in object(value, &here)? {
                    let at = format!("{here}.{key}");
                    match key.as_str() {
                        "themes" => {
                            content.profiles.themes = named(value, &at, Follow::ALL, Follow::name)?;
                        }
                        "effects" => {
                            content.profiles.effects = named(value, &at, Shown::ALL, Shown::name)?;
                        }
                        _ => {
                            notes.push(format!("\"{at}\" isn't something profiles takes; ignored"));
                        }
                    }
                }
            }
            "embeds" => content.embeds = named(value, &here, Follow::ALL, Follow::name)?,
            "activity" => content.activity = named(value, &here, Follow::ALL, Follow::name)?,
            _ => notes.push(format!("\"{here}\" isn't something content takes; ignored")),
        }
    }
    Ok(())
}

/// `"normal"`, `"mono"`, `{ "duotone": { "dark", "light" } }`,
/// `{ "tint": { "colour", "amount" } }` or `{ "dither": { "palette", "matrix",
/// "scale" } }`.
fn read_media(value: &Value, at: &str) -> Result<Media, Error> {
    let wrong = || {
        Error(format!(
            "\"{at}\" is \"normal\", \"mono\", {{ \"duotone\": {{ \"dark\", \"light\" }} }}, {{ \"tint\": {{ \"colour\", \"amount\" }} }} or {{ \"dither\": {{ \"palette\" }} }}"
        ))
    };
    match value {
        Value::String(text) => match text.as_str() {
            "normal" => Ok(Media::Normal),
            "mono" => Ok(Media::Mono),
            _ => Err(wrong()),
        },
        Value::Object(fields) if fields.len() == 1 => {
            let (kind, inner) = fields.iter().next().expect("one field");
            let here = format!("{at}.{kind}");
            let inner = object(inner, &here)?;
            let colour = |key: &str| {
                inner
                    .get(key)
                    .ok_or_else(|| Error(format!("\"{here}\" needs \"{key}\"")))
                    .and_then(|value| colour_at(value, &format!("{here}.{key}")))
            };
            match kind.as_str() {
                "duotone" => Ok(Media::Duotone {
                    dark: colour("dark")?,
                    light: colour("light")?,
                }),
                "tint" => Ok(Media::Tint {
                    colour: colour("colour")?,
                    amount: match inner.get("amount") {
                        Some(amount) => number(amount, &format!("{here}.amount"), (0.0, 1.0))?,
                        None => 0.35,
                    },
                }),
                "dither" => read_dither(inner, &here).map(Media::Dither),
                _ => Err(wrong()),
            }
        }
        _ => Err(wrong()),
    }
}

#[cfg(test)]
mod tests;
