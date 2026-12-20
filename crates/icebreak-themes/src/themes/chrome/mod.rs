//! A theme's `chrome`: the fixed words and small marks the window draws
//! around people's text, so a theme can make it read as a terminal, a zine or
//! a ledger without touching what anything does.
//!
//! Everything here is plain text from closed lists: labels with a few
//! placeholders, marks before and after names, which pictures to leave out,
//! the server rail as a list of names, the composer's prompt and caret, and a
//! status column in the member list. Screen readers keep hearing the stock
//! names, and nothing a theme writes is ever read as markup.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::layout::closed;

use super::package::{Error, Role, colour_at, named, number, object};

mod read;
mod top_bar;

pub(super) use read::*;
pub use top_bar::*;

/// The longest a label is, in characters.
pub const MAX_LABEL: usize = 48;

/// The longest a mark before or after a name is.
pub const MAX_MARK: usize = 8;

/// The longest a status in the member list's column is.
pub const MAX_STATUS: usize = 12;

/// The longest the composer's prompt is.
pub const MAX_PROMPT: usize = 4;

/// The longest the console composer's prompt is.
pub const MAX_CONSOLE_PROMPT: usize = 24;

/// The most servers the top bar's workspaces show.
pub const MAX_WORKSPACES: u32 = 10;

/// What the top bar's centre and right labels may hold.
pub const TOPBAR_PLACEHOLDERS: [&str; 5] = ["name", "server", "channel", "now_playing", "time"];

/// The longest the status line is, in characters.
pub const MAX_STATUS_LINE: usize = 120;

/// The most marks by role a member list takes.
pub const MAX_ROLE_MARKS: usize = 8;

/// The longest a tree row's count is, such as `[{n}!]`.
pub const MAX_COUNT: usize = 16;

/// What a pane's box title may hold.
pub const BOX_PLACEHOLDERS: [&str; 2] = ["name", "n"];

/// The box frame's characters when a theme gives none: corners top left,
/// top right, bottom left, bottom right, then the across and down lines.
pub const BOX_CHARS: [char; 6] = ['┌', '┐', '└', '┘', '─', '│'];

/// What the status line's text may hold.
pub const STATUS_PLACEHOLDERS: [&str; 6] = [
    "time",
    "name",
    "channel",
    "server",
    "typing",
    "unread_channels",
];

closed! {
    /// A fixed string the window shows, which a theme may reword.
    Label {
        /// A line over the member list, such as `$ who`.
        MembersTitle => "members_title",
        /// Each group over the member list: `{role}` and `{n}`.
        MembersGroup => "members_group",
        /// A channel category's heading: `{name}`.
        Category => "category",
        /// The composer's hint in a channel: `{channel}`.
        Composer => "composer",
        /// The divider over the first unread message.
        New => "new",
        /// Who is typing: `{name}` (one name, or several joined) and `{n}`.
        Typing => "typing",
        /// The big line at the very start of a channel: `{channel}`.
        Welcome => "welcome",
        /// The small line at the start of a channel's history: `{channel}`.
        Start => "start",
        /// A line over the server rail in its text mode.
        RailTitle => "rail_title",
        /// A line under the servers in the rail's text mode: `{server}`.
        RailFooter => "rail_footer",
        /// The home row (direct messages) in the rail's text mode.
        RailHome => "rail_home",
        /// A reaction's count when reactions are text: `{n}`.
        Reaction => "reaction",
        /// The root line over a tree of channels: `{server}`.
        TreeRoot => "tree_root",
        /// The channel's topic in the bar over the messages: `{topic}`.
        Topic => "topic",
        /// How many are in the member list, after the topic: `{n}`.
        MemberCount => "member_count",
        /// The day divider between messages: `{date}`.
        Day => "day",
    }
}

impl Label {
    /// The placeholders it may use.
    pub fn placeholders(self) -> &'static [&'static str] {
        match self {
            Self::MembersGroup => &["role", "n"],
            Self::Category => &["name"],
            Self::Composer | Self::Welcome | Self::Start => &["channel"],
            Self::Typing => &["name", "n"],
            Self::RailFooter | Self::TreeRoot => &["server"],
            // The member list's title may count the members.
            Self::Reaction | Self::MemberCount | Self::MembersTitle => &["n"],
            Self::Topic => &["topic"],
            Self::Day => &["date"],
            Self::New | Self::RailTitle | Self::RailHome => &[],
        }
    }

    /// It stands where Icebreak shows people's words or a place's name, so it
    /// has to use one of its placeholders.
    pub fn stands_for_data(self) -> bool {
        matches!(
            self,
            Self::MembersGroup | Self::Category | Self::Composer | Self::Typing | Self::Topic
        )
    }
}

closed! {
    /// Where a mark goes before or after a name.
    Place {
        /// A channel's row in the channel list.
        Channel => "channel",
        /// A server's name in the rail's text mode.
        Server => "server",
        /// A person's row in the member list.
        Member => "member",
        /// The author of a message.
        Author => "author",
        /// The channel's name in the bar over the messages.
        Header => "header",
    }
}

closed! {
    /// What a theme may leave out. Nothing here takes an action away: each
    /// stays a click or a key away, and named for screen readers.
    Hide {
        /// Avatars in the member list.
        MemberAvatars => "member-avatars",
        /// The icon before a channel's name, in the list and the bar.
        ChannelIcons => "channel-icons",
        /// The icon buttons in the bar over the messages: they show while
        /// the pointer is on the bar or one has the keyboard.
        HeaderButtons => "header-buttons",
        /// Servers' icons in the rail: their names as text rows instead, the
        /// same as `rail.mode: "text"`.
        ServerIcons => "server-icons",
        /// Your own avatar in the account panel.
        AccountAvatar => "account-avatar",
        /// The Activity cards over the member list.
        ActivityCards => "activity-cards",
        /// Reactions' chips: each is its emoji and its count as text, such as
        /// `(+3)`.
        ReactionChips => "reaction-chips",
    }
}

closed! {
    /// A list a theme may draw as a file tree, as the `tree` command does:
    /// `├──` before each row, `└──` before a group's last, `│` carrying on
    /// past rows nested under it.
    TreeList {
        /// Channels under their categories, threads and who is in a voice
        /// channel under the channel.
        Channels => "channels",
        /// Members under their groups.
        Members => "members",
        /// The direct messages list.
        Dms => "dms",
        /// The server rail in its text mode.
        Rail => "rail",
        /// A reply's quote as `└─>` instead of the curved spine, and a
        /// thread under its first message as `├─ thread: name`.
        Replies => "replies",
    }
}

closed! {
    /// A pane a theme may frame with box-drawing characters.
    Pane {
        /// The conversation: the messages and the composer under them.
        Chat => "chat",
        /// The sidebar: the channels or the direct messages.
        Sidebar => "sidebar",
        /// The member list.
        Members => "members",
    }
}

closed! {
    /// The theme colour a row's counts take.
    CountInk {
        Danger => "danger",
        Loud => "loud",
        Accent => "accent",
        Text => "text",
        Secondary => "secondary",
        Muted => "muted",
    }
}

/// Panes drawn as a text terminal draws its windows: edges of box-drawing
/// characters, repeated along each side in the code face so they stay
/// crisp at any width, and a title in the top edge, such as
/// `┌─[ #general ]──┐`.
#[derive(Clone, Debug, PartialEq)]
pub struct BoxFrame {
    /// Top left, top right, bottom left, bottom right, across, down.
    pub chars: [char; 6],
    /// The title in each pane's top edge, with `{name}` (the pane's name)
    /// and `{n}` (how many: the member list's people); empty for none.
    pub title: String,
    /// A pane's own title in place of `title`.
    pub titles: BTreeMap<Pane, String>,
    /// The panes framed.
    pub panes: BTreeSet<Pane>,
    /// The lines' colour: a theme colour by name (the tree's when unset),
    /// or ARGB.
    pub ink: Option<TreeInk>,
    pub colour: Option<u32>,
    /// The characters' size in pixels (10–24).
    pub size: f32,
}

impl Default for BoxFrame {
    fn default() -> Self {
        Self {
            chars: BOX_CHARS,
            title: "[ {name} ]".into(),
            titles: BTreeMap::new(),
            panes: Pane::ALL.iter().copied().collect(),
            ink: None,
            colour: None,
            size: 14.0,
        }
    }
}

impl BoxFrame {
    /// The title template for `pane`.
    pub fn title_for(&self, pane: Pane) -> &str {
        self.titles.get(&pane).unwrap_or(&self.title)
    }
}

/// Counts written after the names of rows in a tree, the text rail and the
/// tree sidebar, in place of the stock badge: `[{n}!]` for mentions (a
/// direct message's unread messages), and a mark for a row that is unread
/// without any, such as `(*)`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// With `{n}`; empty keeps the stock badge.
    pub mentions: String,
    /// No placeholders; empty for none.
    pub unread: String,
    /// The mentions' colour; `danger` when unset.
    pub ink: Option<CountInk>,
}

closed! {
    /// The theme colour a tree's lines take.
    TreeInk {
        Faint => "faint",
        Muted => "muted",
        Secondary => "secondary",
        Text => "text",
        Accent => "accent",
    }
}

closed! {
    /// How the server rail shows servers.
    RailMode {
        Icons => "icons",
        Text => "text",
        /// The text rail with each row's icon before its name, as a
        /// vertical tab bar: the server's picture, else its initials.
        Hybrid => "hybrid",
    }
}

closed! {
    /// The ground of the text rail's selected row.
    RailSelected {
        /// The accent, its text on-accent.
        Accent => "accent",
        /// A faint card of the text colour, its text the text colour.
        Neutral => "neutral",
    }
}

/// The text rail's rows (`chrome.rail.rows`); each field left out keeps
/// the stock row.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RailRows {
    /// A row's height (16–48).
    pub height: Option<f32>,
    /// Its ground's corners (0–24), at most half its height.
    pub radius: Option<f32>,
    /// Between rows (0–12).
    pub gap: Option<f32>,
    /// Inside a row, before and after what it shows (0–16).
    pub padding: Option<f32>,
    /// Between the icon and the name (0–16).
    pub spacing: Option<f32>,
    /// The hybrid rail's icon side (12–24).
    pub icon: Option<f32>,
    /// The name's size (11–18).
    pub text: Option<f32>,
    pub selected: Option<RailSelected>,
}

closed! {
    /// The composer's caret.
    Caret { Line => "line", Block => "block" }
}

closed! {
    /// What the top bar's workspaces are.
    Workspaces {
        /// The first servers in the rail's order, those in folders too.
        Servers => "servers",
        /// The rail's top level: each folder as one, and each server
        /// outside a folder.
        Folders => "folders",
    }
}

closed! {
    /// A text effect the top bar plays when what's playing changes.
    BarEffect { None => "none", Decrypt => "decrypt" }
}

/// A thin bar across the window's top, as a tiling desktop's: numbered
/// workspaces on the left, a label in the middle and one on the right.
#[derive(Clone, Debug, PartialEq)]
pub struct TopBar {
    /// How many workspaces (1–10), and what they are.
    pub workspaces: u32,
    pub from: Workspaces,
    /// The labels, with [`TOPBAR_PLACEHOLDERS`].
    pub centre: String,
    pub right: String,
    /// Pixels tall (18–40) and its text's size (9–16).
    pub height: f32,
    pub size: f32,
    /// ARGB; each follows a theme colour when not set: the ground `rail`,
    /// the text `muted`, the current workspace `text`, its underline
    /// `accent` and the hairline under the bar `line`.
    pub ground: Option<u32>,
    pub text: Option<u32>,
    pub current: Option<u32>,
    pub underline: Option<u32>,
    pub line: Option<u32>,
    /// Plays on the right label when what's playing changes.
    pub effect: BarEffect,
    /// A first workspace for the direct messages, its words such as `~`
    /// (at most 3 characters). A theme that hides the rail gets `~` when it
    /// sets none.
    pub home: Option<String>,
}

impl Default for TopBar {
    fn default() -> Self {
        Self {
            workspaces: 5,
            from: Workspaces::Servers,
            centre: String::new(),
            right: String::new(),
            height: 26.0,
            size: 12.0,
            ground: None,
            text: None,
            current: None,
            underline: None,
            line: None,
            effect: BarEffect::None,
            home: None,
        }
    }
}

closed! {
    /// A presence the member list's status column names.
    Presence {
        Online => "online",
        Idle => "idle",
        Dnd => "dnd",
        Offline => "offline",
        Streaming => "streaming",
    }
}

closed! {
    /// A kind of notice in the conversation.
    SystemKind {
        /// Someone joined.
        Join => "join",
        /// Someone left (for a later Icebreak: none are shown yet).
        Leave => "leave",
        /// Any other: a pin, a thread, a call, a poll's result.
        Notice => "notice",
    }
}

#[cfg(test)]
mod tests;
