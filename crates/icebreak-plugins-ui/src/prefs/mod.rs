//! What plugins ask of Icebreak's own surfaces that isn't a drawing or a mark:
//! how the expression picker and the `:` suggestions behave, and the like.
//! Each plugin's asks are kept apart and read together, the first plugin to
//! ask for a thing winning, and they go with the plugin.

mod asked;
mod prefs_more;

pub use asked::*;

/// What a plugin asks of the expression picker and the `:` suggestions
/// (`ui.picker_options`); `None` leaves a thing as Icebreak has it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PickerOptions {
    /// A picked GIF goes into the composer (`true`) instead of being sent.
    pub gif_insert: Option<bool>,
    /// A picked sticker's link goes into the composer instead of being sent.
    pub sticker_insert: Option<bool>,
    /// Emoji this account can't use here are left out of the picker and the
    /// suggestions.
    pub hide_unavailable: Option<bool>,
    /// Servers whose emoji and stickers are left out of the picker and the
    /// suggestions, by id.
    pub hide_servers: Vec<String>,
    /// Which emoji the `:` suggestions offer.
    pub suggest: Option<Suggest>,
    /// Favourite emoji first in the `:` suggestions.
    pub favourites_first: Option<bool>,
    /// The GIF tab opens on the favourites instead of the trending.
    pub gifs_favourites: Option<bool>,
    /// Custom emoji this account can't use where it writes are offered in
    /// the composer's picker and suggestions, and named to the send hooks.
    pub locked_emoji: Option<bool>,
    /// Stickers this account can't send where it is are offered, and one
    /// picked goes through the send hook.
    pub locked_stickers: Option<bool>,
}

/// Which emoji the `:` suggestions offer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Suggest {
    All,
    /// Unicode's alone.
    Unicode,
    /// Unicode's and the open server's own.
    Here,
}

impl Suggest {
    pub fn from_id(id: &str) -> Option<Self> {
        Some(match id {
            "all" => Self::All,
            "unicode" => Self::Unicode,
            "here" => Self::Here,
            _ => return None,
        })
    }
}

/// What a plugin asks of the picture viewer and the players
/// (`ui.media_options`); `None` leaves a thing as Icebreak has it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MediaOptions {
    /// The viewer zooms with the wheel and pans with a drag.
    pub viewer_zoom: Option<bool>,
    /// How much one notch of the wheel zooms, as a share: 0.1 to 5.
    pub zoom_speed: Option<f32>,
    /// The most the viewer zooms in, 1 to 50 times.
    pub max_zoom: Option<f32>,
    /// The wheel zooms the other way.
    pub invert_scroll: Option<bool>,
    /// A video or a sound file starts again when it ends.
    pub video_loop: Option<bool>,
    /// A voice message starts again when it ends.
    pub voice_loop: Option<bool>,
    /// How fast a voice message plays, as Icebreak's own speed button
    /// offers: 0.5 to 2 times.
    pub voice_speed: Option<f32>,
}

/// How the account goes idle (`presence.idle_options`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IdleOptions {
    /// Minutes after the person's last input until Discord shows them idle;
    /// `Some(0)` never, `None` Icebreak's own.
    pub after_minutes: Option<u32>,
    /// They stay shown idle once they're back, until `presence.wake`.
    pub stay: bool,
}

/// How links open (`ui.link_options`); `None` leaves a thing as Icebreak has
/// it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LinkOptions {
    /// A masked link asks before it leaves (`Some(false)`: it opens at once).
    pub ask_masked: Option<bool>,
}

/// A plugin's say in streamer mode (`privacy.request`): held on, or kept
/// off, and the reason Settings shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PrivacyAsk {
    pub on: bool,
    pub reason: Option<String>,
}

/// Every running plugin's say in streamer mode, with the plugins' names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PrivacyAsks {
    /// Those holding it on: the plugin's name and its reason.
    pub on: Vec<(String, Option<String>)>,
    /// Those keeping it off.
    pub off: Vec<(String, Option<String>)>,
}

/// Whose cameras a plugin keeps from showing in the call (`voice.hide_video`):
/// everyone's, or these people's, by their bare ids.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HiddenVideo {
    pub all: bool,
    pub people: Vec<String>,
}

impl HiddenVideo {
    /// Whether the person any of `ids` names is hidden: a participant goes by
    /// more than one id (the call's, their user's), each bare or `discord:`.
    pub fn hides(&self, ids: &[&str]) -> bool {
        self.all
            || ids.iter().any(|id| {
                let bare = id.strip_prefix("discord:").unwrap_or(id);
                !bare.is_empty() && self.people.iter().any(|person| person == bare)
            })
    }

    /// Nobody is hidden.
    pub fn is_empty(&self) -> bool {
        !self.all && self.people.is_empty()
    }
}

/// The patterns a plugin gives a message's time in, by its day
/// (`ui.time_options`), moment.js's tokens; one left out keeps Icebreak's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TimeOptions {
    pub same_day: Option<String>,
    pub last_day: Option<String>,
    pub last_week: Option<String>,
    pub other: Option<String>,
}

/// A suggestion a plugin offers after `:` and a few letters, among Icebreak's
/// own: its name (what the typing matches), what choosing it writes, and a
/// line beside it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Suggestion {
    pub name: String,
    pub insert: String,
    pub detail: String,
}

/// How many suggestions one plugin offers.
pub const SUGGESTIONS: usize = 512;

/// One tab, or bookmark, of a plugin's strip (`ui.set_tabs`), checked: its
/// colour read, its room as the plugin named it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tab {
    pub id: String,
    pub label: String,
    pub room: Option<String>,
    pub icon: Option<String>,
    pub unread: Option<bool>,
    pub mentions: Option<u32>,
    pub compact: bool,
    pub active: bool,
    pub closable: bool,
    pub tooltip: Option<String>,
    pub colour: Option<u32>,
}

impl Tab {
    /// The bridge's checked view, read.
    pub fn from_view(view: &icebreak_plugin_api::call::TabView) -> Self {
        Self {
            id: view.id.clone(),
            label: view.label.trim().to_owned(),
            room: view.room.clone().filter(|room| !room.is_empty()),
            icon: view.icon.clone(),
            unread: view.unread,
            mentions: view.mentions,
            compact: view.compact,
            active: view.active,
            closable: view.closable.unwrap_or(true),
            tooltip: view.tooltip.clone().filter(|tip| !tip.trim().is_empty()),
            colour: view
                .colour
                .as_deref()
                .and_then(icebreak_plugin_api::text::colour),
        }
    }
}

/// Where a plugin's strip sits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StripPlace {
    #[default]
    Top,
    Bottom,
}

/// Where a tab's number badge sits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Numbers {
    #[default]
    None,
    Left,
    Right,
}

/// A plugin's tab strip over (or under) the conversation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TabStrip {
    pub tabs: Vec<Tab>,
    pub bookmarks: Vec<Tab>,
    pub place: StripPlace,
    pub add_button: bool,
    pub close_buttons: bool,
    pub numbers: Numbers,
    pub opens_rooms: bool,
    /// How wide a tab is, in percent of the window's own width.
    pub width_percent: u16,
}

impl TabStrip {
    /// The bridge's checked call, read.
    pub fn from_call(asked: &icebreak_plugin_api::call::UiSetTabs) -> Self {
        Self {
            tabs: asked.tabs.iter().map(Tab::from_view).collect(),
            bookmarks: asked.bookmarks.iter().map(Tab::from_view).collect(),
            place: match asked.position.as_deref() {
                Some("bottom") => StripPlace::Bottom,
                _ => StripPlace::Top,
            },
            add_button: asked.add_button.unwrap_or(false),
            close_buttons: asked.close_buttons.unwrap_or(true),
            numbers: match asked.numbers.as_deref() {
                Some("left") => Numbers::Left,
                Some("right") => Numbers::Right,
                _ => Numbers::None,
            },
            opens_rooms: asked.opens_rooms.unwrap_or(true),
            width_percent: asked.width_percent.unwrap_or(100),
        }
    }

    /// Nothing to draw: no tabs, no bookmarks and no plus button.
    pub fn is_empty(&self) -> bool {
        self.tabs.is_empty() && self.bookmarks.is_empty() && !self.add_button
    }

    /// The tab, or bookmark, with `id`.
    pub fn tab(&self, id: &str) -> Option<&Tab> {
        self.tabs
            .iter()
            .chain(self.bookmarks.iter())
            .find(|tab| tab.id == id)
    }
}

/// What one entry of a plugin's column is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ColumnKind {
    /// A folder's face over its servers.
    Folder,
    /// One server.
    Server,
    /// A line.
    Divider,
    /// The plugin's own tile.
    Item,
}

impl ColumnKind {
    pub fn id(&self) -> &'static str {
        match self {
            Self::Folder => "folder",
            Self::Server => "server",
            Self::Divider => "divider",
            Self::Item => "item",
        }
    }
}

/// One entry of a plugin's column by the rail (`ui.set_column`), checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColumnEntry {
    pub kind: ColumnKind,
    pub id: String,
    pub label: String,
    pub icon: Option<String>,
    pub badge: String,
    pub unread: bool,
    pub selected: bool,
    pub tooltip: Option<String>,
    pub colour: Option<u32>,
}

impl ColumnEntry {
    /// The bridge's checked view, read; a server's id bare, as the rail
    /// names it with `discord:` in front.
    pub fn from_view(view: &icebreak_plugin_api::call::ColumnItem) -> Self {
        let kind = match view.kind.as_str() {
            "folder" => ColumnKind::Folder,
            "server" => ColumnKind::Server,
            "divider" => ColumnKind::Divider,
            _ => ColumnKind::Item,
        };
        let id = view.id.clone().unwrap_or_default();
        let id = match kind {
            ColumnKind::Server => icebreak_plugin_api::shapes::server(&id).to_owned(),
            _ => id,
        };
        Self {
            kind,
            id,
            label: view.label.as_deref().unwrap_or_default().trim().to_owned(),
            icon: view.icon.clone(),
            badge: view.badge.clone().unwrap_or_default(),
            unread: view.unread,
            selected: view.selected,
            tooltip: view.tooltip.clone().filter(|tip| !tip.trim().is_empty()),
            colour: view
                .colour
                .as_deref()
                .and_then(icebreak_plugin_api::text::colour),
        }
    }
}

/// A plugin's column between the rail and the channel list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SideColumn {
    pub entries: Vec<ColumnEntry>,
    pub folder_faces: bool,
    pub keep_open: bool,
}

impl SideColumn {
    /// The bridge's checked call, read.
    pub fn from_call(asked: &icebreak_plugin_api::call::UiSetColumn) -> Self {
        Self {
            entries: asked.items.iter().map(ColumnEntry::from_view).collect(),
            folder_faces: asked.folder_faces.unwrap_or(true),
            keep_open: asked.keep_open.unwrap_or(false),
        }
    }

    /// Whether the column shows: it has entries, or was asked to stay.
    pub fn shows(&self) -> bool {
        !self.entries.is_empty() || self.keep_open
    }

    /// The folders it lists, which the rail keeps closed.
    pub fn folders(&self) -> impl Iterator<Item = &str> {
        self.entries
            .iter()
            .filter(|entry| entry.kind == ColumnKind::Folder)
            .map(|entry| entry.id.as_str())
    }
}

/// A pane of the window a plugin folds (`ui.fold_panes`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FoldPane {
    /// The channel list beside the rail.
    Sidebar,
    /// The member list beside the conversation.
    Members,
}

impl FoldPane {
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "sidebar" => Some(Self::Sidebar),
            "members" => Some(Self::Members),
            _ => None,
        }
    }

    pub const fn id(self) -> &'static str {
        match self {
            Self::Sidebar => "sidebar",
            Self::Members => "members",
        }
    }
}

/// How a plugin folds one pane (`ui.fold_panes`), checked and filled in.
#[derive(Clone, Debug, PartialEq)]
pub struct Fold {
    /// The sliver left while it's folded, in px.
    pub width: f32,
    /// How long the pointer rests on it before it unrolls, and how long
    /// after it leaves before it folds, in ms.
    pub open_ms: u32,
    pub close_ms: u32,
    /// Unrolled, it lies over the chat with the theme's shadow; otherwise
    /// it takes its room.
    pub over: bool,
    /// What the channel list's sliver shows.
    pub unread: bool,
    pub voice: bool,
    pub server_icon: bool,
    /// The pin at the top of the unrolled pane.
    pub pin_button: bool,
    /// Unrolled over the chat, it casts the theme's shadow on it.
    pub shadow: bool,
    /// How long it takes to unroll or fold, in ms; 0 snaps.
    pub animate_ms: u32,
    /// It starts pinned: open and taking its room, as the plugin kept it.
    pub pinned: bool,
}

#[cfg(test)]
mod tests;
