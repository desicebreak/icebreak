//! Colours that people and servers chose, kept readable on whatever ground
//! the theme gives them.

use rune::{Color, El, Gradient};

use crate::look::{Look, rgb};

/// How much brighter or darker than its ground a name is at least. Discord's
/// own role colours pass on its dark and light grounds, bar the darkest.
const NAME: f32 = 3.5;

/// `color` pulled toward `toward` until it is `least` times as bright or as
/// dark as `ground`.
pub fn readable(color: Color, ground: Color, toward: Color, least: f32) -> Color {
    let mut color = color;
    for _ in 0..16 {
        if contrast(color, ground) >= least {
            break;
        }
        color = color.mix(toward, 0.15);
    }
    color
}

pub fn contrast(a: Color, b: Color) -> f32 {
    let (a, b) = (a.luminance(), b.luminance());
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

impl Look {
    /// A role's or person's colour (`0xRRGGBB`) for words on `ground`, one of
    /// this theme's.
    pub fn name(&self, color: u32, ground: Color) -> Color {
        readable(rgb(color), ground, self.text, NAME)
    }

    /// `label` in the up to five evenly spaced colours of someone's name
    /// style, readable on `ground`.
    pub fn styled(&self, label: El, colors: &[u32], ground: Color) -> El {
        match colors {
            [] => label,
            [only] => label.color(self.name(*only, ground)),
            _ => {
                let mut stops = [(0., self.text); 5];
                let n = colors.len().min(stops.len());
                for (i, &color) in colors.iter().take(n).enumerate() {
                    stops[i] = (i as f32 / (n - 1) as f32, self.name(color, ground));
                }
                label.text_gradient(Gradient::linear_deg(90., &stops[..n]))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use icebreak_themes::theme::BUILT_IN;

    use super::*;

    #[test]
    fn names_read_on_every_themes_grounds() {
        for theme in BUILT_IN {
            let look = Look::of(&theme.theme);
            for ground in [look.chat, look.sidebar, look.raised, look.rail] {
                let text = contrast(look.text, ground);
                for color in [0x000000, 0x010101, 0xffffff, 0x992d22, 0x0000ff, 0xffff00] {
                    let name = contrast(look.name(color, ground), ground);
                    assert!(
                        name >= NAME.min(text * 0.7),
                        "{color:06x} in {}: {name}",
                        theme.id
                    );
                }
            }
        }
    }

    #[test]
    fn a_colour_that_reads_stays_as_it_is() {
        let look = Look::default();
        assert_eq!(look.name(0x1abc9c, look.chat), rgb(0x1abc9c));
    }
}
