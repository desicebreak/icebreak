//! A profile's own two colours behind it, as its owner chose them: darkened
//! (or, on a light theme, lightened) as Discord does, the theme's fainter
//! words lifted to read on them, with surfaces that let them through.

use icebreak_model::chat::Profile;
use icebreak_rune_kit::{
    ink::contrast,
    look::{Look, rgb},
};
use rune::{Color, El};

/// How much of a chosen colour Discord covers.
const COVERED: f32 = 0.6;
/// How far a card on the colours stands out from them.
const RAISED: f32 = 0.09;
/// The least contrast, as WCAG measures it, of each weight of words on them.
const TEXT: f32 = 4.5;
const SECONDARY: f32 = 4.5;
const MUTED: f32 = 4.0;

/// What a profile is drawn on, and the look of what's on it.
pub(super) struct Ground {
    /// The window's look with the surfaces a profile's parts are drawn on,
    /// and its fainter words as strong as the colours need.
    pub look: Look,
    /// The colours at the top and the bottom, and those of the edge.
    colours: Option<([Color; 2], [Color; 2])>,
}

impl Ground {
    pub fn of(look: &Look, profile: &Profile) -> Self {
        let Some(theme) = profile.theme else {
            return Self {
                look: *look,
                colours: None,
            };
        };
        let edge = theme.map(rgb);
        let ground = theme.map(|colour| covered(look, colour));
        let over = |part| look.text.alpha(part);
        Self {
            look: Look {
                sidebar: ground[0],
                raised: over(RAISED),
                field: over(RAISED),
                hover: over(0.08),
                active: over(0.16),
                line: over(0.14),
                secondary: lifted(look, look.secondary, &ground, SECONDARY),
                muted: lifted(look, look.muted, &ground, MUTED),
                ..*look
            },
            colours: Some((ground, edge)),
        }
    }

    /// `card` on the profile's colours, edged with them.
    pub fn under(&self, card: El) -> El {
        match self.colours {
            Some(([top, bottom], [first, second])) => card
                .fill(top)
                .gradient(top, bottom)
                .border_gradient(2.0, first, second),
            None => card.fill(self.look.sidebar).border(1.0, self.look.line),
        }
    }
}

/// The least `ink` reads on any of `grounds`, or on a card over one.
fn worst(ink: Color, text: Color, grounds: &[Color]) -> f32 {
    grounds
        .iter()
        .flat_map(|ground| [*ground, ground.mix(text, RAISED)])
        .map(|ground| contrast(ink, ground))
        .fold(f32::INFINITY, f32::min)
}

/// `colour` covered as far as Discord does, or further where the theme's
/// text wouldn't read on it or on a card over it.
fn covered(look: &Look, colour: u32) -> Color {
    let end = if look.sidebar.luminance() < 0.5 {
        0
    } else {
        255
    };
    (0..=8)
        .map(|step| under(colour, end, COVERED + step as f32 * 0.05))
        .find(|ground| worst(look.text, look.text, &[*ground]) >= TEXT)
        .unwrap_or(look.sidebar)
}

/// `colour` (`0xRRGGBB`) under `part` of `cover`, blended as Discord's page is,
/// in sRGB: Rune's colours mix in linear light, which stays brighter.
fn under(colour: u32, cover: u8, part: f32) -> Color {
    let blend = |from: u8| (f32::from(from) * (1.0 - part) + f32::from(cover) * part) as u8;
    let [_, red, green, blue] = colour.to_be_bytes();
    Color::srgb_u8(blend(red), blend(green), blend(blue))
}

/// A fainter ink taken towards the text as far as `least` asks, rather than
/// the colours covered until it reads.
fn lifted(look: &Look, ink: Color, grounds: &[Color], least: f32) -> Color {
    (0..=10)
        .map(|step| ink.mix(look.text, step as f32 / 10.0))
        .find(|ink| worst(*ink, look.text, grounds) >= least)
        .unwrap_or(look.text)
}

#[cfg(test)]
mod tests {
    use icebreak_themes::theme::BUILT_IN;

    use super::*;

    #[test]
    fn words_read_on_any_profiles_colours_in_every_theme() {
        for theme in BUILT_IN {
            let look = Look::of(&theme.theme);
            for colour in [0x00ffff, 0xff6600, 0xffffff, 0x000000, 0xffff00, 0x5865f2] {
                let profile = Profile {
                    theme: Some([colour, 0xff6600]),
                    ..Default::default()
                };
                let look = Ground::of(&look, &profile).look;
                let grounds = [look.sidebar];
                for (ink, least) in [(look.text, TEXT), (look.muted, MUTED)] {
                    let reads = worst(ink, look.text, &grounds);
                    assert!(reads >= least, "{colour:06x} in {}: {reads}", theme.id);
                }
            }
        }
    }

    #[test]
    fn a_profile_without_colours_keeps_the_themes() {
        let look = Look::of(&BUILT_IN[0].theme);
        assert_eq!(Ground::of(&look, &Profile::default()).look, look);
        let themed = Profile {
            theme: Some([0x00ffff, 0xff6600]),
            ..Default::default()
        };
        let ground = Ground::of(&look, &themed).look;
        let teal = ground.sidebar;
        assert!(teal.g > 0.05 && teal.r < 0.01, "the colour still shows");
        assert_eq!(ground.text, look.text, "the words stay the theme's");
    }
}
