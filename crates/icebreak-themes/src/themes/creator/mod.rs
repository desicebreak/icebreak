//! The theme creator: a handful of plain choices — an accent, a ground, a
//! picture, a message style, corners, a font, density and glass — made into
//! a whole theme package. Every colour is derived from the accent and the
//! ground, and nudged until it passes the readability checks [`check`]
//! applies, so a theme made here always installs. See `docs/themes.md`.
//!
//! Nothing here touches the window: the interface keeps a [`Spec`], asks
//! [`derive`] for colours, and writes [`manifest`] with the files
//! [`store_picture`] and [`store_font`] put in the theme's folder.
//!
//! [`check`]: super::check

use std::fmt::Write as _;

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use serde_json::{Value, json};

use super::check::{self, MAX_FONT_BYTES, MAX_IMAGE_BYTES, contrast};

use super::package::READABLE;

use super::{MANIFEST, THEME_API};

mod manifest;
mod palette;
mod prepared_picture;

pub use manifest::*;
pub use palette::*;
pub use prepared_picture::*;

/// Where a creator theme keeps its picture.
pub const PICTURE: &str = "art/picture.jpg";

/// The soft backdrop glass shows when there's no picture.
pub const BACKDROP: &str = "art/backdrop.jpg";

/// What the theme's ground is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Background {
    #[default]
    Dark,
    Light,
    /// The chosen picture, under a dark interface.
    Picture,
}

/// How messages are laid out: `layout.messages`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Messages {
    #[default]
    Flat,
    Bubbles,
    Cards,
    Irc,
}

/// Spacing: `spacing.density`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Density {
    Compact,
    #[default]
    Cozy,
    Roomy,
}

/// The picture a theme was made from: its colours, as the creator read them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Picture {
    /// The average of its 16 × 16 sample, as the checks read it, `0xRRGGBB`.
    pub mean: u32,
    /// Its main colours, the most used first, `0xRRGGBB`.
    pub palette: Vec<u32>,
}

/// A font the person brought, kept in the theme's `fonts/`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ImportedFont {
    /// Its file in the theme's folder, `fonts/…`.
    pub file: String,
    /// The family its name table gives.
    pub family: String,
    /// Its licence, from its name table, if it says.
    pub licence: Option<String>,
    /// Some basic Latin characters are missing and draw in the default font.
    pub partial: bool,
}

/// Everything the creator asks, as `layout.toml` keeps it with the custom
/// theme it made.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Spec {
    /// `0xRRGGBB`.
    pub accent: u32,
    /// The colour whose hue tints the grounds, `0xRRGGBB`.
    pub ground: u32,
    pub background: Background,
    /// 0 to 100: how much the picture is blurred.
    pub blur: u8,
    /// 0 to 100: how much the picture is dimmed, at least what text needs.
    pub dim: u8,
    pub messages: Messages,
    /// 0 square to 100 round; 50 is Icebreak's own corners.
    pub corners: u8,
    /// A font's key: one of [`FONTS`], or an imported font's file.
    pub body: String,
    /// The headings' font, or `None` for the body's.
    pub headings: Option<String>,
    pub density: Density,
    pub glass: bool,
    pub picture: Option<Picture>,
    pub fonts: Vec<ImportedFont>,
    /// The built-in theme it started from, whose colours stand under the
    /// ones it sets while its light or dark matches; `None` for Icebreak's
    /// own.
    pub base: Option<String>,
    /// Every hairline outline's width in pixels, 0 to 4; 1 is Icebreak's own.
    pub outline: u8,
    /// How much of the desktop shows through the window, and how it's
    /// blurred or frosted: the theme's `window` layer, none while its
    /// see-through is 0.
    pub window: super::window::Window,
}

impl Default for Spec {
    fn default() -> Self {
        Self {
            accent: 0xffbf47,
            ground: 0x1e1f24,
            background: Background::Dark,
            blur: 40,
            dim: 35,
            messages: Messages::Flat,
            corners: 50,
            body: "default".to_owned(),
            headings: None,
            density: Density::Cozy,
            glass: false,
            picture: None,
            fonts: Vec::new(),
            base: None,
            outline: 1,
            window: super::window::Window::default(),
        }
    }
}

/// A font the creator offers, which ships with Icebreak (`assets/fonts/`, each
/// under the SIL Open Font License 1.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuiltInFont {
    pub key: &'static str,
    /// What the creator calls it.
    pub label: &'static str,
    /// The family Icebreak already registers it under, for its sample.
    pub family: &'static str,
    pub weight: i32,
    /// Its file in `assets/fonts/`; the default font has none.
    pub file: Option<&'static str>,
    /// Its typeface's own name, for the licence.
    pub typeface: &'static str,
}

/// The fonts the creator offers, in its order.
pub const FONTS: [BuiltInFont; 8] = [
    BuiltInFont {
        key: "default",
        label: "Default",
        family: "",
        weight: 500,
        file: None,
        typeface: "DM Sans",
    },
    BuiltInFont {
        key: "readable",
        label: "Readable",
        family: "Atkinson Hyperlegible Next",
        weight: 400,
        file: Some("AtkinsonHyperlegibleNext-Regular.ttf"),
        typeface: "Atkinson Hyperlegible Next",
    },
    BuiltInFont {
        key: "slab",
        label: "Slab",
        family: "Tempo",
        weight: 600,
        file: Some("DisplayName-Tempo.ttf"),
        typeface: "Zilla Slab",
    },
    BuiltInFont {
        key: "modern",
        label: "Modern",
        family: "Modern",
        weight: 500,
        file: Some("DisplayName-Modern.ttf"),
        typeface: "MuseoModerno",
    },
    BuiltInFont {
        key: "playful",
        label: "Playful",
        family: "Monkey Bars",
        weight: 700,
        file: Some("DisplayName-MonkeyBars.ttf"),
        typeface: "Playpen Sans",
    },
    BuiltInFont {
        key: "hand",
        label: "Handwritten",
        family: "Journal",
        weight: 700,
        file: Some("DisplayName-Journal.ttf"),
        typeface: "Kalam",
    },
    BuiltInFont {
        key: "pixel",
        label: "Pixel",
        family: "8Bit",
        weight: 500,
        file: Some("DisplayName-8Bit.ttf"),
        typeface: "Pixelify Sans",
    },
    BuiltInFont {
        key: "tech",
        label: "Tech",
        family: "Mainframe",
        weight: 700,
        file: Some("DisplayName-Mainframe.ttf"),
        typeface: "Orbitron",
    },
];

/// Eight accents that read well on dark and light grounds alike.
pub const ACCENTS: [u32; 8] = [
    0xffbf47, // marigold, Yap's own
    0xff6b6b, // coral
    0xff7ac6, // pink
    0xb18cff, // violet
    0x5b8cff, // blue
    0x2ec5d3, // teal
    0x4ccf7e, // green
    0xa3b1c6, // slate
];

// Colour, in OKLab and OKLCh, where lightness steps look even.

fn to_linear(value: f64) -> f64 {
    if value <= 0.040_45 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn to_gamma(value: f64) -> f64 {
    if value <= 0.003_130_8 {
        value * 12.92
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    }
}

/// `0xRRGGBB` as OKLCh: lightness 0–1, chroma, hue in degrees.
pub fn lch(colour: u32) -> [f64; 3] {
    let channel = |shift: u32| to_linear(f64::from((colour >> shift) & 0xff) / 255.0);
    let (r, g, b) = (channel(16), channel(8), channel(0));
    let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
    let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
    let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
    let lightness = 0.210_454_255_3 * l + 0.793_617_785 * m - 0.004_072_046_8 * s;
    let a = 1.977_998_495_1 * l - 2.428_592_205 * m + 0.450_593_709_9 * s;
    let bb = 0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766 * s;
    let hue = bb.atan2(a).to_degrees().rem_euclid(360.0);
    [lightness, a.hypot(bb), hue]
}

/// OKLCh as linear sRGB, which may be out of gamut.
fn linear_of([lightness, chroma, hue]: [f64; 3]) -> [f64; 3] {
    let (a, b) = (
        chroma * hue.to_radians().cos(),
        chroma * hue.to_radians().sin(),
    );
    let l = (lightness + 0.396_337_777_4 * a + 0.215_803_757_3 * b).powi(3);
    let m = (lightness - 0.105_561_345_8 * a - 0.063_854_172_8 * b).powi(3);
    let s = (lightness - 0.089_484_177_5 * a - 1.291_485_548 * b).powi(3);
    [
        4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s,
        -1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s,
        -0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701 * s,
    ]
}

/// OKLCh as `0xRRGGBB`, its chroma lowered until it fits in sRGB.
pub fn from_lch([lightness, chroma, hue]: [f64; 3]) -> u32 {
    let lightness = lightness.clamp(0.0, 1.0);
    let fits = |chroma: f64| {
        linear_of([lightness, chroma, hue])
            .iter()
            .all(|value| (-0.000_1..=1.000_1).contains(value))
    };
    let mut chroma = chroma.max(0.0);
    if !fits(chroma) {
        let (mut low, mut high) = (0.0, chroma);
        for _ in 0..24 {
            let middle = (low + high) / 2.0;
            if fits(middle) {
                low = middle;
            } else {
                high = middle;
            }
        }
        chroma = low;
    }
    let [r, g, b] = linear_of([lightness, chroma, hue])
        .map(|value| (to_gamma(value.clamp(0.0, 1.0)) * 255.0).round() as u32);
    (r << 16) | (g << 8) | b
}

fn opaque(colour: u32) -> u32 {
    0xff00_0000 | (colour & 0xff_ffff)
}

/// The least contrast a colour has against each of some grounds.
fn worst(colour: u32, grounds: &[u32]) -> f64 {
    grounds
        .iter()
        .map(|ground| contrast(opaque(colour), opaque(*ground)))
        .fold(f64::INFINITY, f64::min)
}

/// Moves a colour's lightness away from the grounds, a little at a time,
/// until it reads at `needed` against all of them; then drains its chroma if
/// lightness alone can't. Quietly: the person only sees a colour that reads.
pub fn nudge(colour: u32, grounds: &[u32], needed: f64, lighter: bool) -> u32 {
    if worst(colour, grounds) >= needed {
        return colour;
    }
    let [mut lightness, mut chroma, hue] = lch(colour);
    for _ in 0..200 {
        lightness = (lightness + if lighter { 0.005 } else { -0.005 }).clamp(0.0, 1.0);
        if lightness <= 0.0 || lightness >= 1.0 {
            chroma *= 0.8;
        }
        let candidate = from_lch([lightness, chroma, hue]);
        if worst(candidate, grounds) >= needed {
            return candidate;
        }
    }
    if lighter { 0xffffff } else { 0x000000 }
}

/// What text needs, with a margin over the checks' bar.
const TEXT: f64 = READABLE + 0.15;

/// What secondary and muted text need over art, with a margin.
const HINT: f64 = check::art::HINT + 0.2;

/// A theme's colours, as the creator made them.
#[derive(Clone, Debug, PartialEq)]
pub struct Derived {
    pub dark: bool,
    /// The built-in theme its colours stand over.
    pub base: &'static str,
    /// Every colour it sets, by its name in [`COLOURS`](super::package::COLOURS),
    /// as `0xAARRGGBB`.
    pub colours: Vec<(&'static str, u32)>,
    /// How dimmed the picture is, 0–1: the person's choice, or more where
    /// text needs it.
    pub dim: f32,
    /// How much of a glass pane's ground covers what's behind it, 0–1.
    pub glass_opacity: f32,
}

impl Derived {
    pub fn colour(&self, token: &str) -> Option<u32> {
        self.colours
            .iter()
            .find(|(name, _)| *name == token)
            .map(|(_, colour)| *colour)
    }

    fn set(&mut self, token: &'static str, colour: u32) {
        match self.colours.iter_mut().find(|(name, _)| *name == token) {
            Some(slot) => slot.1 = colour,
            None => self.colours.push((token, colour)),
        }
    }
}

#[cfg(test)]
mod tests;
