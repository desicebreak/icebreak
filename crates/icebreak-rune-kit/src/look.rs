//! The window's colours and type. The colours are the core's built-in
//! themes, converted to Rune colours when a theme is applied.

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

impl Look {
    pub fn of(theme: &Theme) -> Self {
        Self {
            rail: colour(theme.rail),
            sidebar: colour(theme.sidebar),
            chat: colour(theme.chat),
            raised: colour(theme.raised),
            panel: colour(theme.panel),
            field: colour(theme.field),
            hover: colour(theme.hover),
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
        }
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
    fn a_size_scales_every_message_style_alike() {
        let big = Chat::new(24);
        assert_eq!(big.body().size, 24.0);
        assert_eq!(big.small().size, 18.0);
        assert_eq!(big.name().weight, 500.0);
        assert_eq!(Chat::new(12).body().size, 12.0);
    }
}
