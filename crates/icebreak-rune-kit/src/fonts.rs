//! The fonts the window carries, and how Rune is given them.
//!
//! DM Sans (with its italic) is the window's sans, and Mozilla's Twemoji
//! (`twemoji-colr`, a COLR colour font with the joins for flags, skin tones and
//! ZWJ sequences in it) draws emoji. Both are registered at start through
//! `AppSpec::fonts`: Rune wraps the bytes in place, so the binary's own pages
//! back them and only what text draws is read, and with fonts given Rune
//! doesn't load its built-in Inter.
//! Each of the eleven display name fonts is registered when a name in it is
//! first on screen (`name_text`), and all of them when the chooser opens
//! (`name_fonts`). Everything else, the scripts DM Sans lacks and the
//! monospace face, Rune finds on the system when text first needs it.

use std::{borrow::Cow, sync::OnceLock};

use rune::{El, Family, TextStyle, Tx, text};

/// The family text draws in, `AppSpec::families`' sans.
pub const SANS: &str = "DM Sans";

/// The family name of the Twemoji font, which `App::emoji_family` makes Rune
/// draw emoji clusters with.
pub const TWEMOJI: &str = "Twemoji Mozilla";

pub const DM_SANS: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../assets/fonts/dm-sans/DMSans[opsz,wght].ttf"
));
const DM_SANS_ITALIC: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../assets/fonts/dm-sans/DMSans-Italic[opsz,wght].ttf"
));
pub(crate) const TWEMOJI_FONT: &[u8] = include_bytes!(concat!(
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

/// The family each of `NAME_FONTS` registered as, in its order.
static NAMES: [OnceLock<Family>; 11] = [const { OnceLock::new() }; 11];

/// Where `font_id` is in `NAME_FONTS`: not for Discord's default (11) or an
/// id it doesn't have.
fn slot(font_id: u8) -> Option<usize> {
    NAME_FONTS.iter().position(|(id, _)| *id == font_id)
}

/// Registers one display name font with Rune, once: the first call reads the
/// file's family name from the font, and later calls do nothing. Rune draws a
/// name in it only after this, from the next frame.
fn name_font(font_id: u8, tx: &mut Tx) {
    let Some(at) = slot(font_id) else { return };
    NAMES[at].get_or_init(|| {
        tx.add_static_font(NAME_FONTS[at].1)
            .first()
            .and_then(|name| Family::try_intern(name))
            .unwrap_or(Family::Sans)
    });
}

/// Registers every display name font, for the chooser that shows them all.
pub fn name_fonts(tx: &mut Tx) {
    for (id, _) in NAME_FONTS {
        name_font(id, tx);
    }
}

/// The family to draw a name in the display name font `font_id` in: DM
/// Sans for Discord's default (11), an unknown id, or while the font isn't
/// registered.
pub fn name_family(font_id: u8) -> Family {
    slot(font_id)
        .and_then(|at| NAMES[at].get())
        .copied()
        .unwrap_or(Family::Sans)
}

/// A person's `name` in their display name font, at `style`'s size and
/// weight. A font not yet registered is registered when the name first comes
/// on screen, so names nobody scrolls to cost nothing.
pub fn name_text(font_id: u8, name: &str, style: TextStyle) -> El {
    let shown = shown_name(font_id, name);
    let label = text(&*shown).font(style.family(name_family(font_id)));
    if slot(font_id).is_none_or(|at| NAMES[at].get().is_some()) {
        return label;
    }
    // Keyed by the font, so a name that changes fonts is seen anew.
    label
        .key(format!("name-font/{font_id}"))
        .on_visible_any(move |on, tx| {
            if on {
                name_font(font_id, tx);
            }
        })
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
