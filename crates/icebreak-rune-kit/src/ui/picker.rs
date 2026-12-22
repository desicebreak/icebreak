//! State the window keeps between frames for `view/picker`.

use rune::TextEdit;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PickerTab {
    #[default]
    Emoji,
    Gifs,
    Stickers,
}

/// What the picker gives an emoji to: the composer, a message to react to,
/// or the custom status.
#[allow(
    dead_code,
    reason = "the profile page opens it for the status emoji once it has one"
)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum PickerTarget {
    #[default]
    Composer,
    React(String),
    Status,
}

/// Window-local state for the Expression Picker modal.
pub struct PickerUi {
    /// Last measured composer input in window coordinates.
    pub composer_bounds: Option<[f32; 4]>,
    pub open: bool,
    pub target: PickerTarget,
    /// The emoji the picker gave the custom status.
    pub status_emoji: Option<String>,
    pub tab: PickerTab,
    pub hovered: Option<String>,
    pub tones_open: bool,
    pub emoji_query: TextEdit,
    pub gif_query: TextEdit,
    pub told_gif_query: String,
    pub sticker_query: TextEdit,
    pub told_sticker_query: String,
    pub kept_emoji: Vec<String>,
    pub shown_gifs: Vec<(String, u32, u32)>,
    pub shown_stickers: Vec<String>,
}

impl Default for PickerUi {
    fn default() -> Self {
        Self {
            open: false,
            composer_bounds: None,
            target: PickerTarget::Composer,
            status_emoji: None,
            tab: PickerTab::Emoji,
            hovered: None,
            tones_open: false,
            emoji_query: TextEdit::new(""),
            gif_query: TextEdit::new(""),
            told_gif_query: String::new(),
            sticker_query: TextEdit::new(""),
            told_sticker_query: String::new(),
            kept_emoji: Vec::new(),
            shown_gifs: Vec::new(),
            shown_stickers: Vec::new(),
        }
    }
}

/// Reuse the server editor's permission checks and upload flow.
pub fn open_emoji_settings(w: &mut crate::window::Window, server: String) {
    use icebreak_app_state::{Action, SettingsAction};
    use icebreak_protocol::chat::SettingsSection;
    w.dispatch(Action::Settings(SettingsAction::OpenServerSettings(server)));
    w.dispatch(Action::Settings(SettingsAction::ServerSettingsSection(
        SettingsSection::Emoji,
    )));
}
