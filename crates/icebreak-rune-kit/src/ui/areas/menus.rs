//! State the window keeps between frames for `area/menus`.

use crate::ui::menu;

/// An emoji's or a sticker's card that's open, and where it was pressed.
pub struct EmojiCard {
    pub subject: crate::emoji_card::Subject,
    pub at: (f32, f32),
}

/// What this area keeps between frames.
#[derive(Default)]
pub struct Ui {
    /// The right-click menu that's open.
    pub menu: Option<menu::Menu>,
    /// Text a row chose to copy, which the next sync puts on the clipboard.
    pub copy: Option<String>,
    /// A page a row chose to open in the browser.
    pub open: Option<String>,
    /// Browse Channels' search of the channels' names.
    pub browse_filter: rune::TextEdit,
    /// Where the role card opens, while it's open.
    pub role_at: Option<(f32, f32)>,
    /// A mutual server's card: its id and where it opens.
    pub server_card: Option<(String, (f32, f32))>,
    pub emoji_card: Option<EmojiCard>,
    /// Start call's saved Don't ask again was told to the core.
    pub told_skip: bool,
}
