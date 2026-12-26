//! State the window keeps between frames for `view/picker`.

use std::ops::Range;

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
    /// The message box of the thread beside.
    Aside,
    React(String),
    Status,
}

/// Window-local state for the Expression Picker modal.
pub struct PickerUi {
    /// Last measured composer input in window coordinates.
    pub composer_bounds: Option<[f32; 4]>,
    /// The same of the thread beside's.
    pub aside_bounds: Option<[f32; 4]>,
    pub open: bool,
    /// The tabbed picker's width while its edge is dragged; else it's the
    /// one kept.
    pub width: Option<f32>,
    pub target: PickerTarget,
    /// The emoji the picker gave the custom status.
    pub status_emoji: Option<String>,
    pub tab: PickerTab,
    pub hovered: Option<String>,
    /// The sections with half of them on screen, by their place on the rail.
    pub seen_sections: std::collections::BTreeSet<usize>,
    /// The section of the first row on screen of the long list of emoji.
    pub row_section: Option<usize>,
    /// The titles of the sections folded away.
    pub folded: std::collections::HashSet<String>,
    pub tones_open: bool,
    pub emoji_query: TextEdit,
    pub gif_query: TextEdit,
    pub told_gif_query: String,
    pub sticker_query: TextEdit,
    pub told_sticker_query: String,
    /// The rows of the tab's list on screen; none until it says.
    pub rows: Range<usize>,
    /// What the pictures near those rows were last asked for with.
    pub asked: Option<PickerAsked>,
    /// How many emoji and stickers were asked for and not let go of.
    pub loaded: usize,
    /// The GIF search the pointer rests on the card of, and when it's asked
    /// for ahead of the click; without a term, those trending.
    pub resting: Option<(Option<String>, f64)>,
}

/// What decides which pictures a list has ready: another of any of these
/// asks again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickerAsked {
    /// The list's stamp, which no other list has.
    pub plan: u64,
    pub columns: usize,
    pub rows: Range<usize>,
    /// How many sections are folded away.
    pub folded: usize,
}

impl Default for PickerUi {
    fn default() -> Self {
        Self {
            open: false,
            width: None,
            composer_bounds: None,
            aside_bounds: None,
            target: PickerTarget::Composer,
            status_emoji: None,
            tab: PickerTab::Emoji,
            hovered: None,
            seen_sections: Default::default(),
            row_section: None,
            folded: Default::default(),
            tones_open: false,
            emoji_query: TextEdit::new(""),
            gif_query: TextEdit::new(""),
            told_gif_query: String::new(),
            sticker_query: TextEdit::new(""),
            told_sticker_query: String::new(),
            rows: 0..0,
            asked: None,
            loaded: 0,
            resting: None,
        }
    }
}

impl PickerUi {
    /// The section the rail marks: the first of them on screen.
    pub fn current_section(&self) -> usize {
        self.seen_sections
            .first()
            .copied()
            .or(self.row_section)
            .unwrap_or(0)
    }

    /// A section came on screen or left it.
    pub fn see_section(&mut self, at: usize, shown: bool) {
        if shown {
            self.seen_sections.insert(at);
        } else {
            self.seen_sections.remove(&at);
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
