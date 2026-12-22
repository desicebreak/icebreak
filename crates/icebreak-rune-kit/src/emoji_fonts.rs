//! Which emoji the fonts in use can draw, for the lists that offer them.
//!
//! The bundled Twemoji draws every emoji of its Unicode version and older. A
//! newer one is left to the system's emoji font (`fonts.rs`), and is offered
//! only when that font has every part of it, so no list shows an empty box,
//! and the parts join into one emoji.

use std::{cell::RefCell, collections::HashMap};

use icebreak_model::emoji;
use rune::{TextStyle, text::measure};

/// The colour emoji fonts Linux, Windows and Apple's systems carry.
const SYSTEM_EMOJI: [&str; 3] = ["Noto Color Emoji", "Segoe UI Emoji", "Apple Color Emoji"];

/// Whether the emoji `glyph` can be drawn. Anything but a newer Unicode emoji
/// can, a custom emoji's key included.
pub fn draws(glyph: &str) -> bool {
    thread_local! {
        // A few hundred newer emoji at most, skin tones included.
        static KNOWN: RefCell<HashMap<&'static str, bool>> = RefCell::default();
    }
    let Some(glyph) = emoji::unicode_glyph(glyph).filter(|glyph| emoji::is_newer(glyph)) else {
        return true;
    };
    if let Some(known) = KNOWN.with_borrow(|known| known.get(glyph).copied()) {
        return known;
    }
    let drawn = system_has(glyph) && joins(glyph);
    KNOWN.with_borrow_mut(|known| known.insert(glyph, drawn));
    drawn
}

/// Whether one of the system's emoji fonts maps every character of `glyph`
/// but the joiners and variation selectors between them.
fn system_has(glyph: &str) -> bool {
    let parts: Vec<char> = glyph
        .chars()
        .filter(|&point| point != '\u{200D}' && point != '\u{FE0F}')
        .collect();
    SYSTEM_EMOJI
        .iter()
        .any(|family| rune::text::family_coverage(family, &parts) == Some(parts.len()))
}

/// Whether `glyph` comes out about as wide as one emoji: the parts of a
/// sequence a font doesn't know are drawn side by side.
fn joins(glyph: &str) -> bool {
    let style = TextStyle::new(32.0, 400.0);
    let width = |text: &str| measure(text, &[], style, None).0;
    width(glyph) < width("\u{1F600}") * 1.7
}

/// The tone `tone` of `glyph` when that draws, `glyph` itself otherwise.
pub fn toned(glyph: &'static str, tone: u8) -> &'static str {
    let toned = emoji::with_tone(glyph, tone);
    if draws(toned) { toned } else { glyph }
}

#[cfg(test)]
mod tests {
    use icebreak_model::emoji::table;

    #[test]
    fn twemoji_has_every_emoji_not_marked_newer() {
        let font = ttf_parser::Face::parse(crate::fonts::TWEMOJI_FONT, 0).unwrap();
        let mut checked = 0;
        for emoji in (0..table::CATEGORIES).flat_map(table::category) {
            let tones = (1..=5).filter_map(|tone| emoji.toned(tone));
            for emoji in std::iter::once(emoji).chain(tones) {
                if emoji.newer() {
                    continue;
                }
                let joiners = |&point: &char| point != '\u{200D}' && point != '\u{FE0F}';
                for point in emoji.glyph().chars().filter(joiners) {
                    assert!(font.glyph_index(point).is_some(), "{}", emoji.name());
                }
                checked += 1;
            }
        }
        assert!(checked > 3000, "{checked}");
    }
}
