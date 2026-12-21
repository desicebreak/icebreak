use super::*;

/// One plugin's asks, by its place in the names.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Asked {
    pub(super) plugin: usize,
    pub(super) picker: Option<PickerOptions>,
    pub(super) suggestions: Vec<Suggestion>,
    pub(super) media: Option<MediaOptions>,
    pub(super) time: Option<TimeOptions>,
    pub(super) hidden_video: Option<HiddenVideo>,
    pub(super) links: Option<LinkOptions>,
    pub(super) privacy: Option<PrivacyAsk>,
    /// The parts of the window it hides (`ui.hide_parts`).
    pub(super) hidden_parts: Vec<crate::ui::Part>,
    /// The colours it lays over the theme (`ui.set_colors`), by token.
    pub(super) colours: Vec<(&'static str, u32)>,
    /// How the account goes idle (`presence.idle_options`).
    pub(super) idle: Option<IdleOptions>,
    /// Its tab strip (`ui.set_tabs`).
    pub(super) tabs: Option<TabStrip>,
    /// Its column by the rail (`ui.set_column`).
    pub(super) column: Option<SideColumn>,
    /// The panes it folds (`ui.fold_panes`).
    pub(super) fold_sidebar: Option<Fold>,
    pub(super) fold_members: Option<Fold>,
    /// A dot by the name of the room in split view (`ui.mark_beside`).
    pub(super) beside_dot: bool,
}

/// Every plugin's asks.
#[derive(Clone, Debug, Default)]
pub struct Prefs {
    pub(super) asked: Vec<Asked>,
    pub(super) changes: u64,
    /// Spoilers to show, for the window to take.
    pub(super) reveals: Vec<(String, Option<String>)>,
    /// Folders to open or close, for the window to take.
    pub(super) folder_acts: Vec<(String, bool)>,
    /// Where typing goes, beside the conversation or in it
    /// (`ui.focus_beside`), for the window to take.
    pub(super) focus_acts: Vec<String>,
    /// Panes to pin or unpin (`ui.pin_pane`), for the window to take.
    pub(super) pin_acts: Vec<(FoldPane, bool)>,
}

/// One of the things a plugin asks, as it arrives.
#[derive(Clone, Debug, PartialEq)]
pub enum Pref {
    Picker(Option<PickerOptions>),
    Suggestions(Vec<Suggestion>),
    Media(Option<MediaOptions>),
    Time(Option<TimeOptions>),
    /// Cameras kept from showing in the call; `None` shows them again.
    HideVideo(Option<HiddenVideo>),
    /// How links open; `None` takes the ask back.
    Links(Option<LinkOptions>),
    /// Streamer mode held on or kept off; `None` takes the say back.
    Privacy(Option<PrivacyAsk>),
    /// The parts of the window to hide; an empty list shows them again.
    HiddenParts(Vec<crate::ui::Part>),
    /// Colours over the theme, by token; an empty list takes them back.
    Colours(Vec<(&'static str, u32)>),
    /// How the account goes idle; `None` takes the ask back.
    Idle(Option<IdleOptions>),
    /// The plugin's tab strip; `None` takes it away.
    Tabs(Option<TabStrip>),
    /// The plugin's column by the rail; `None` takes it away.
    Column(Option<SideColumn>),
    /// Show a message's spoilers, or every message's in a room: an act, not
    /// a setting, which the window takes once.
    Reveal {
        room: String,
        message: Option<String>,
    },
    /// Open or close a folder of the rail: an act the window takes once.
    FolderOpen {
        folder: String,
        open: bool,
    },
    /// The panes it folds, in place of its last ask; `None`s unfold them.
    Folds {
        sidebar: Option<Fold>,
        members: Option<Fold>,
    },
    /// A dot by the name of the room in split view, or none.
    BesideDot(bool),
    /// Typing goes beside the conversation (`beside`), into it (`main`) or
    /// to the other side (`other`): an act the window takes once.
    FocusBeside(String),
    /// Pin a folded pane open, or unpin it: an act the window takes once.
    PinPane {
        pane: FoldPane,
        pinned: bool,
    },
}
