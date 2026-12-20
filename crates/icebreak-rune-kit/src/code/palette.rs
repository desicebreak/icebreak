//! The colours code takes from the active theme. A theme has no hues beyond
//! its accent and danger, so the rest are fixed hues set at the lightness and
//! saturation its code ground wants (bright on a dark ground, deep on a light
//! one), and each is moved toward the text colour until it reads on it.
//! Comments and punctuation are the theme's own muted and secondary.

use std::hash::{Hash, Hasher};

use rune::Color;

use crate::look::Look;

/// What a token is coloured as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Keyword,
    String,
    Number,
    Function,
    Type,
    Comment,
    Punctuation,
    Attribute,
    Property,
    Regex,
    Link,
    Added,
    Removed,
}

const ROLES: usize = 13;

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    colors: [Color; ROLES],
    /// Tells one theme's from another's, for the caches.
    pub key: u64,
}

/// How much brighter or darker than its ground text must be, WCAG's ratio.
const READABLE: f32 = 4.5;

impl Palette {
    pub fn of(look: &Look) -> Self {
        let dark = Self::dark(look);
        let (lightness, saturation) = if dark { (0.72, 0.62) } else { (0.34, 0.70) };
        let hue = |degrees: f32| hsl(degrees, saturation, lightness);
        let ground = look.rail;
        let ok = |color: Color| readable(color, ground, look.text);
        let mut colors = [look.text; ROLES];
        let mut set = |role: Role, color: Color| colors[role as usize] = ok(color);
        set(Role::Keyword, hue(285.0));
        set(Role::String, hue(140.0));
        set(Role::Number, hue(28.0));
        set(Role::Function, hue(215.0));
        set(Role::Type, hue(178.0));
        set(Role::Attribute, hue(48.0));
        set(Role::Property, hue(200.0));
        set(Role::Regex, hue(340.0));
        set(Role::Comment, look.muted);
        set(Role::Punctuation, look.secondary);
        set(Role::Link, look.accent);
        set(Role::Added, hue(140.0));
        set(Role::Removed, look.danger);
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        for color in colors.iter().chain([&look.rail, &look.text]) {
            [color.r, color.g, color.b]
                .map(f32::to_bits)
                .hash(&mut hasher);
        }
        Self {
            colors,
            key: hasher.finish(),
        }
    }

    /// Whether the code ground is a dark one.
    pub fn dark(look: &Look) -> bool {
        look.rail.luminance() < 0.18
    }

    pub fn colour(&self, role: Role) -> Color {
        self.colors[role as usize]
    }
}

/// `color` pulled toward `toward` until it is `READABLE` times as bright or
/// as dark as `ground`.
fn readable(color: Color, ground: Color, toward: Color) -> Color {
    let mut color = color;
    for _ in 0..10 {
        if contrast(color, ground) >= READABLE {
            break;
        }
        color = color.mix(toward, 0.15);
    }
    color
}

fn contrast(a: Color, b: Color) -> f32 {
    let (a, b) = (a.luminance(), b.luminance());
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// sRGB from hue (degrees), saturation and lightness.
pub(super) fn hsl(hue: f32, saturation: f32, lightness: f32) -> Color {
    let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let sector = hue.rem_euclid(360.0) / 60.0;
    let x = chroma * (1.0 - (sector % 2.0 - 1.0).abs());
    let (r, g, b) = match sector as u32 {
        0 => (chroma, x, 0.0),
        1 => (x, chroma, 0.0),
        2 => (0.0, chroma, x),
        3 => (0.0, x, chroma),
        4 => (x, 0.0, chroma),
        _ => (chroma, 0.0, x),
    };
    let m = lightness - chroma / 2.0;
    let byte = |channel: f32| ((channel + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    Color::srgb_u8(byte(r), byte(g), byte(b))
}

#[cfg(test)]
mod tests {
    use icebreak_themes::theme::BUILT_IN;

    use super::*;

    #[test]
    fn every_built_in_theme_gets_readable_code_colours() {
        for built_in in BUILT_IN {
            let look = Look::of(&built_in.theme);
            let palette = Palette::of(&look);
            for role in [
                Role::Keyword,
                Role::String,
                Role::Number,
                Role::Function,
                Role::Type,
                Role::Attribute,
                Role::Property,
                Role::Regex,
            ] {
                let ratio = contrast(palette.colour(role), look.rail);
                assert!(ratio >= 3.0, "{} {role:?}: {ratio}", built_in.id);
            }
        }
    }

    #[test]
    fn light_and_dark_themes_get_different_palettes() {
        let keys: std::collections::HashSet<u64> = BUILT_IN
            .iter()
            .map(|built_in| Palette::of(&Look::of(&built_in.theme)).key)
            .collect();
        assert!(keys.len() > 1);
        assert!(BUILT_IN.iter().any(|b| Palette::dark(&Look::of(&b.theme))));
    }

    #[test]
    fn hsl_hits_the_primaries() {
        let red = hsl(0.0, 1.0, 0.5);
        assert!(red.r > 0.99 && red.g < 0.01 && red.b < 0.01);
    }
}
