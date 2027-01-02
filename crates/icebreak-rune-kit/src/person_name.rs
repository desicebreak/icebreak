//! Someone's name in a list or over a message, as Discord's client draws it:
//! in the font of their display name style always, and in the style's colours
//! only while what it names is lit, under the pointer or open. The rest of
//! the time it has the place's own colour, so a screen of names stays calm.

use icebreak_model::chat::NameStyle;
use rune::{Color, El, TextStyle};

use crate::{fonts, look::Look};

/// Discord's default display name font.
const PLAIN: u8 = 11;

/// `name` in `style`'s font, at `size`. `lit` is the ground it's on while its
/// style's colours show; without it the name is in `ink`.
pub fn view(
    look: &Look,
    name: &str,
    style: Option<&NameStyle>,
    size: TextStyle,
    ink: Color,
    lit: Option<Color>,
) -> El {
    let font = style.map_or(PLAIN, |style| style.font);
    let label = fonts::name_text(font, name, size).color(ink);
    match style.zip(lit) {
        Some((style, ground)) => look.styled(label, style.colors(), ground),
        None => label,
    }
}
