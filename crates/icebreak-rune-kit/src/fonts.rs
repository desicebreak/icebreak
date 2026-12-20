//! The fonts the window carries, and how Rune is given them.
//!
//! DM Sans (with its italic) is the window's sans, and Mozilla's Twemoji
//! (`twemoji-colr`, a COLR colour font with the joins for flags, skin tones and
//! ZWJ sequences in it) draws emoji. Both are registered at start through
//! `AppSpec::fonts`: Rune wraps the bytes in place, so the binary's own pages
//! back them and only what text draws is read, and with fonts given Rune
//! doesn't load its built-in Inter.
//! The eleven display name fonts are only registered when a name is drawn in
//! one (`name_fonts`). Everything else, the scripts DM Sans lacks and the
//! monospace face, Rune finds on the system when text first needs it.

use std::{borrow::Cow, sync::OnceLock};

use rune::{Family, Tx};

/// The family text draws in, `AppSpec::families`' sans.
pub const SANS: &str = "DM Sans";

/// The family name of the Twemoji font, which `App::emoji_family` makes Rune
/// draw emoji clusters with.
pub const TWEMOJI: &str = "Twemoji Mozilla";

pub(crate) const DM_SANS: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../assets/fonts/dm-sans/DMSans[opsz,wght].ttf"
));
const DM_SANS_ITALIC: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../assets/fonts/dm-sans/DMSans-Italic[opsz,wght].ttf"
));
const TWEMOJI_FONT: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../assets/fonts/twemoji-mozilla/TwemojiMozilla.ttf"
));

/// The fonts registered at start: `AppSpec::fonts`.
pub const STARTUP: &[&[u8]] = &[DM_SANS, DM_SANS_ITALIC, TWEMOJI_FONT];

macro_rules! name_font {
    ($file:literal) => {
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/fonts/display-names/",
            $file
        ))
        .as_slice()
    };
}

/// Discord's display name fonts, by `font_id` (the ids `view::name_style`
/// offers), with the file each is.
const NAME_FONTS: [(u8, &[u8]); 11] = [
    (12, name_font!("DisplayName-Tempo.ttf")),
    (3, name_font!("DisplayName-Sakura.ttf")),
    (4, name_font!("DisplayName-Jellybean.ttf")),
    (6, name_font!("DisplayName-Modern.ttf")),
    (7, name_font!("DisplayName-Medieval.otf")),
    (8, name_font!("DisplayName-8Bit.ttf")),
    (10, name_font!("DisplayName-Vampyre.ttf")),
    (13, name_font!("DisplayName-MonkeyBars.ttf")),
    (14, name_font!("DisplayName-Mainframe.ttf")),
    (15, name_font!("DisplayName-Headbang.ttf")),
    (16, name_font!("DisplayName-Journal.ttf")),
];

/// The families the name fonts registered as, by `font_id`.
static NAMES: OnceLock<[(u8, Family); 11]> = OnceLock::new();

/// Registers the display name fonts with Rune, once: the first call reads
/// each file's family name from its font, and later calls do nothing. Rune
/// draws a name in one only after this, from the next frame.
pub fn name_fonts(tx: &mut Tx) {
    NAMES.get_or_init(|| {
        NAME_FONTS.map(|(id, bytes)| {
            let family = tx
                .add_static_font(bytes)
                .first()
                .and_then(|name| Family::try_intern(name))
                .unwrap_or(Family::Sans);
            (id, family)
        })
    });
}

/// The family to draw a name in the display name font `font_id` in: DM
/// Sans for Discord's default (11), an unknown id, or while the fonts aren't
/// registered (`name_fonts`).
pub fn name_family(font_id: u8) -> Family {
    NAMES
        .get()
        .and_then(|names| names.iter().find(|(id, _)| *id == font_id))
        .map_or(Family::Sans, |(_, family)| *family)
}

/// A name as it's given to Rune in font `font_id`. Journal has no space,
/// only a no-break one, and a font's missing-glyph box is drawn for a space
/// rather than one taken from a fallback.
pub fn shown_name(font_id: u8, name: &str) -> Cow<'_, str> {
    if font_id == 16 && name.contains(' ') {
        name.replace(' ', "\u{a0}").into()
    } else {
        name.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn journal_takes_no_break_spaces() {
        assert_eq!(shown_name(16, "a b"), "a\u{a0}b");
        assert_eq!(shown_name(12, "a b"), "a b");
        assert!(matches!(shown_name(16, "ab"), Cow::Borrowed(_)));
    }

    #[test]
    fn the_name_fonts_are_the_default_until_they_are_registered() {
        assert_eq!(
            name_family(3),
            Family::Sans,
            "not before they're registered"
        );
        assert_eq!(name_family(11), Family::Sans, "the default is DM Sans");
        assert_eq!(name_family(99), Family::Sans, "an unknown id too");
        assert_eq!(NAME_FONTS.len(), 11);
    }

    #[test]
    fn the_start_up_fonts_are_the_sans_the_italic_and_twemoji() {
        for bytes in STARTUP {
            assert_eq!(&bytes[..4], [0, 1, 0, 0], "a TrueType font");
        }
        assert!(
            STARTUP[2].windows(4).any(|tag| tag == b"COLR"),
            "Twemoji is a colour font"
        );
    }
}
