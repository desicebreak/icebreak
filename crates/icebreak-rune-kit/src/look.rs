//! The window's colours and type. The colours are the core's built-in
//! themes, converted to Rune colours when a theme is applied.

use std::hash::{DefaultHasher, Hash, Hasher};

use icebreak_themes::theme::{BUILT_IN, Colour, Theme};
use rune::{Color, TextStyle};

/// The theme used when no preference has been saved.
const DEFAULT: &str = "bonfire";

/// The colours the views read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub rail: Color,
    pub sidebar: Color,
    pub chat: Color,
    pub raised: Color,
    pub panel: Color,
    pub field: Color,
    pub hover: Color,
    /// A message's row under the pointer.
    pub row_hover: Color,
    pub active: Color,
    pub line: Color,
    /// The spine from a reply to the message it answers.
    pub spine: Color,
    pub text: Color,
    pub secondary: Color,
    pub muted: Color,
    pub faint: Color,
    pub accent: Color,
    pub on_accent: Color,
    pub danger: Color,
    pub on_danger: Color,
    pub avatar: Color,
    /// How large messages' text is drawn (Accessibility's text size in chat).
    pub size: Chat,
}

/// `part` of the way from one colour to another as the eye sees it, so the
/// same step shows as much on a dark theme as on a light one.
fn step(from: Color, to: Color, part: f32) -> Color {
    let (from, to) = (from.to_oklab(), to.to_oklab());
    Color::from_oklab(std::array::from_fn(|at| {
        from[at] + (to[at] - from[at]) * part
    }))
}

impl Look {
    /// `theme`'s colours, its words kept readable ([`crate::contrast`]).
    pub fn of(theme: &Theme) -> Self {
        let mut look = Self {
            rail: colour(theme.rail),
            sidebar: colour(theme.sidebar),
            chat: colour(theme.chat),
            raised: colour(theme.raised),
            panel: colour(theme.panel),
            field: colour(theme.field),
            hover: colour(theme.hover),
            row_hover: colour(theme.row_hover),
            active: colour(theme.active),
            line: colour(theme.line),
            spine: colour(theme.reply_spine),
            text: colour(theme.text),
            secondary: colour(theme.secondary),
            muted: colour(theme.muted),
            faint: colour(theme.faint),
            accent: colour(theme.accent),
            on_accent: colour(theme.on_accent),
            danger: colour(theme.danger),
            on_danger: colour(theme.on_danger),
            avatar: colour(theme.avatar),
            size: Chat::default(),
        };
        crate::contrast::protect(&mut look);
        look
    }

    /// The ground of a word set apart in a message, such as `code` or a
    /// time: a step from the chat's, so it shows in every theme.
    pub fn chip(&self) -> Color {
        step(self.chat, self.text, 0.1)
    }

    /// `ground` under the pointer: a step towards the text's colour.
    pub fn lift(&self, ground: Color) -> Color {
        step(ground, self.text, 0.08)
    }

    /// The ground of a plain button: a step above a card's, so the button
    /// shows on one.
    pub fn button(&self) -> Color {
        self.lift(self.raised)
    }

    /// What covers a hidden spoiler, and fills a switch that's off.
    pub fn cover(&self) -> Color {
        step(self.chat, self.text, 0.2)
    }

    /// An address in a text: blue enough to read on the chat's ground.
    pub fn link(&self) -> Color {
        rgb(if self.chat.luminance() > 0.4 {
            0x006ce7
        } else {
            0x70b5ff
        })
    }

    /// What tells a text kept as it was drawn that its colours or its size
    /// changed since, as with another theme.
    pub fn stamp(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        for color in [
            self.chat,
            self.rail,
            self.raised,
            self.text,
            self.secondary,
            self.muted,
            self.faint,
            self.accent,
            self.on_accent,
        ] {
            bits(color).hash(&mut hasher);
        }
        self.size.hash(&mut hasher);
        hasher.finish()
    }

    pub fn from_id(id: Option<&str>) -> (&'static str, Self) {
        let wanted = id.unwrap_or(DEFAULT);
        let built_in = BUILT_IN
            .iter()
            .find(|built_in| built_in.id == wanted)
            .or_else(|| BUILT_IN.iter().find(|built_in| built_in.id == DEFAULT))
            .unwrap_or(&BUILT_IN[0]);
        (built_in.id, Self::of(&built_in.theme))
    }
}

/// A colour as something that hashes.
pub fn bits(color: Color) -> [u32; 4] {
    [color.r, color.g, color.b, color.a].map(f32::to_bits)
}

impl Default for Look {
    fn default() -> Self {
        Self::from_id(None).1
    }
}

pub fn colour(colour: Colour) -> Color {
    Color::srgba_u8(colour.red(), colour.green(), colour.blue(), colour.alpha())
}

/// A name's colour as Discord gives it (`0xRRGGBB`).
pub fn rgb(rgb: u32) -> Color {
    Color::srgb(rgb)
}

/// Type sizes, as icebreak-iced's `fonts` sets them.
pub mod type_ {
    use super::TextStyle;

    pub const BODY: TextStyle = TextStyle::new(15.0, 400.0);
    pub const NAME: TextStyle = TextStyle::new(15.0, 600.0);
    pub const MENU: TextStyle = TextStyle::new(14.0, 500.0);
    pub const ROW: TextStyle = TextStyle::new(15.0, 500.0);
    /// A right-click menu's rows.
    pub const CONTEXT: TextStyle = TextStyle::new(13.0, 500.0);
    pub const SMALL: TextStyle = TextStyle::new(12.0, 500.0);
    pub const HEADING: TextStyle = TextStyle::new(12.0, 600.0);
    pub const TITLE: TextStyle = TextStyle::new(16.0, 600.0);
    pub const HERO: TextStyle = TextStyle::new(24.0, 700.0);
    /// A settings page's name in its head.
    pub const HEAD: TextStyle = TextStyle::new(14.0, 600.0);
    /// A group of settings' title, as Discord's settings head one.
    pub const CARD: TextStyle = TextStyle::new(22.0, 500.0);
}

/// The type in messages: the scale above, at Accessibility's text size in
/// chat. One scale for every message view (the text, names, times, tags and
/// reactions) so a size is chosen in one place; the rest of the window
/// keeps its own sizes. The default is 16 px with a 22 px line box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Chat {
    px: u8,
}

impl Default for Chat {
    fn default() -> Self {
        Self::new(crate::prefs::applied::DEFAULT_TEXT_SIZE)
    }
}

impl Chat {
    pub fn new(px: u8) -> Self {
        Self { px }
    }

    /// `style` at this size's share of the default's, to the half pixel.
    pub fn scaled(self, style: TextStyle) -> TextStyle {
        let scale = f32::from(self.px) / f32::from(crate::prefs::applied::DEFAULT_TEXT_SIZE);
        TextStyle {
            size: (style.size * scale * 2.0).round() / 2.0,
            ..style
        }
    }

    pub fn body(self) -> TextStyle {
        self.chat_line(400.0)
    }

    pub fn name(self) -> TextStyle {
        self.chat_line(500.0)
    }

    fn chat_line(self, weight: f32) -> TextStyle {
        let size = f32::from(self.px);
        TextStyle {
            line_height: size * 1.375,
            ..TextStyle::new(size, weight)
        }
    }

    pub fn small(self) -> TextStyle {
        self.scaled(type_::SMALL)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_chat_uses_sixteen_pixel_text_on_twenty_two_pixel_lines() {
        let chat = Chat::default();
        assert_eq!(chat.body().size, 16.0);
        assert_eq!(chat.body().line_height, 22.0);
        assert_eq!(chat.name().line_height, 22.0);
        assert_eq!(chat.small(), type_::SMALL);
    }

    #[test]
    fn another_theme_or_size_changes_the_stamp() {
        let (dark, light) = (
            Look::from_id(None).1,
            Look {
                chat: Color::WHITE,
                text: Color::BLACK,
                ..Look::default()
            },
        );
        assert_eq!(dark.stamp(), Look::default().stamp());
        assert_ne!(dark.stamp(), light.stamp());
        let big = Look {
            size: Chat::new(24),
            ..dark
        };
        assert_ne!(dark.stamp(), big.stamp());
        assert_ne!(dark.link(), light.link(), "darker on a light ground");
    }

    #[test]
    fn a_size_scales_every_message_style_alike() {
        let big = Chat::new(24);
        assert_eq!(big.body().size, 24.0);
        assert_eq!(big.small().size, 18.0);
        assert_eq!(big.name().weight, 500.0);
        assert_eq!(Chat::new(12).body().size, 12.0);
    }
}
