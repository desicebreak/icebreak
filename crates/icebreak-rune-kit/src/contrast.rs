//! The contrast protector: a theme's words kept readable whatever colours
//! its maker chose. It's on unless Appearance's "Protect contrast" is off.
//!
//! Contrast is measured as APCA does (<https://apcacontrast.com>), which
//! weighs light words on a dark ground apart from dark words on a light one,
//! as eyes do. WCAG 2's ratio prefers black on a mid red, where white reads
//! better.

use std::cell::Cell;

use rune::Color;

use crate::look::Look;

/// What `layout.toml` keeps the switch under.
pub const KEY: &str = "protect_contrast";

/// The contrast a button's words need before they're left alone, and how
/// much better others have to be to take their place.
const ON_BUTTON: f32 = 60.0;
const BETTER: f32 = 6.0;

/// The least contrast for each weight of text, on every ground it's on.
const TEXT: f32 = 65.0;
const SECONDARY: f32 = 50.0;
const MUTED: f32 = 35.0;
const FAINT: f32 = 20.0;

thread_local! {
    static ON: Cell<bool> = const { Cell::new(true) };
}

/// Turns the protector on or off for the looks made from now on; whether
/// that changed it.
pub fn set(on: bool) -> bool {
    ON.replace(on) != on
}

/// How much `ink` stands out on `ground`, 0 to about 108.
pub fn readability(ink: Color, ground: Color) -> f32 {
    let (ink, ground) = (bright(ink), bright(ground));
    let apart = if ground > ink {
        ground.powf(0.56) - ink.powf(0.57)
    } else {
        ink.powf(0.62) - ground.powf(0.65)
    };
    let apart = apart * 1.14;
    if apart < 0.1 {
        0.0
    } else {
        (apart - 0.027) * 100.0
    }
}

/// A colour's brightness as APCA has it, near-blacks lifted as a screen's are.
fn bright(color: Color) -> f32 {
    // Rune's colours are linear; APCA starts from a screen's own values.
    let [red, green, blue] = [color.r, color.g, color.b]
        .map(|part| rune::color::srgb_encode(part.clamp(0.0, 1.0)).powf(2.4));
    let bright = 0.212_672_9 * red + 0.715_152_2 * green + 0.072_175 * blue;
    bright + (0.022 - bright).max(0.0).powf(1.414)
}

/// `look` with its words readable, unless the protector is off: a button's
/// in white or black where the theme's are hard to read on it, and the rest
/// no fainter than they need to be on any ground they're on.
pub(crate) fn protect(look: &mut Look) {
    if !ON.get() {
        return;
    }
    look.on_accent = on_button(look.on_accent, look.accent);
    look.on_danger = on_button(look.on_danger, look.danger);
    let grounds = [
        look.chat,
        look.sidebar,
        look.rail,
        look.raised,
        look.panel,
        look.field,
    ];
    let end = [Color::WHITE, Color::BLACK]
        .into_iter()
        .max_by(|one, two| worst(*one, &grounds).total_cmp(&worst(*two, &grounds)))
        .unwrap_or(look.text);
    look.text = lifted(look.text, &grounds, end, TEXT);
    look.secondary = lifted(look.secondary, &grounds, look.text, SECONDARY);
    look.muted = lifted(look.muted, &grounds, look.text, MUTED);
    look.faint = lifted(look.faint, &grounds, look.text, FAINT);
}

fn on_button(ink: Color, ground: Color) -> Color {
    let now = readability(ink, ground);
    if now >= ON_BUTTON {
        return ink;
    }
    let other = if readability(Color::WHITE, ground) >= readability(Color::BLACK, ground) {
        Color::WHITE
    } else {
        Color::BLACK
    };
    if readability(other, ground) >= now + BETTER {
        other
    } else {
        ink
    }
}

fn worst(ink: Color, grounds: &[Color]) -> f32 {
    grounds
        .iter()
        .map(|ground| readability(ink, *ground))
        .fold(f32::INFINITY, f32::min)
}

/// `ink` taken towards `end` only as far as `least` asks.
fn lifted(ink: Color, grounds: &[Color], end: Color, least: f32) -> Color {
    (0..=20)
        .map(|step| ink.mix(end, step as f32 / 20.0))
        .find(|ink| worst(*ink, grounds) >= least)
        .unwrap_or(end)
}

#[cfg(test)]
mod tests {
    use icebreak_themes::theme::BUILT_IN;

    use super::*;
    use crate::look::rgb;

    #[test]
    fn contrast_is_what_apca_publishes() {
        for (ink, ground, published) in [
            (0x888888, 0xffffff, 63.06),
            (0xffffff, 0x888888, 68.54),
            (0x000000, 0xaaaaaa, 58.15),
            (0xaaaaaa, 0x000000, 56.24),
            (0x112233, 0xddeeff, 91.67),
            (0xddeeff, 0x112233, 93.07),
        ] {
            let reads = readability(rgb(ink), rgb(ground));
            assert!(
                (reads - published).abs() < 0.2,
                "{ink:06x} on {ground:06x}: {reads}, not {published}"
            );
        }
    }

    #[test]
    fn black_on_a_mid_red_turns_white_and_dark_on_gold_stays() {
        let red = rgb(0xff4d6d);
        assert_eq!(on_button(Color::BLACK, red), Color::WHITE);
        let ink = rgb(0x1d1607);
        assert_eq!(on_button(ink, rgb(0xf5c451)), ink);
    }

    #[test]
    fn every_built_in_theme_reads() {
        for theme in BUILT_IN {
            let look = Look::of(&theme.theme);
            for (name, ink, ground, least) in [
                ("button", look.on_accent, look.accent, 45.0),
                ("danger", look.on_danger, look.danger, 45.0),
                ("text", look.text, look.raised, TEXT),
                ("secondary", look.secondary, look.raised, SECONDARY),
                ("muted", look.muted, look.raised, MUTED),
                ("faint", look.faint, look.raised, FAINT),
            ] {
                let reads = readability(ink, ground);
                assert!(reads >= least, "{name} in {}: {reads}", theme.id);
            }
        }
    }

    #[test]
    fn turned_off_a_theme_keeps_its_own_colours() {
        let theme = &BUILT_IN[0].theme;
        let mut bad = *theme;
        bad.text = bad.chat;
        bad.muted = bad.chat;
        let fixed = Look::of(&bad);
        assert_ne!(fixed.text, fixed.chat);
        assert!(set(false));
        let kept = Look::of(&bad);
        assert!(set(true));
        assert_eq!(kept.text, kept.chat);
    }
}
