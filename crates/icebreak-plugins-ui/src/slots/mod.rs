//! What plugins draw in the interface's slots, as the application keeps
//! it: one widget tree per plugin and slot, which the plugin runtime sets
//! and clears through [`Output`], and the UI shows only when a slot's count
//! of changes moved; and what they draw under messages, kept for the
//! [`DECORATIONS`] messages decorated last.

use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
};

use super::ui::{Limits, PluginName, Tone, Tree};

mod badge;
mod discord_pictures;
mod new;
mod time_options;

pub use badge::*;

/// A place in the interface where plugins draw.
///
/// Each is named by a dotted id that says where it is (`menu.message`,
/// `voice.panel`), the way the theme system will name the window's parts, so
/// a slot and the part around it can share a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Slot {
    /// A notice above the conversation.
    Banner,
    /// A toast in the window's corner, gone after a few seconds.
    Toast,
    /// Buttons beside the composer's.
    Composer,
    /// Buttons on a message's hover bar, acting on that message.
    HoverBar,
    /// Under a message, one tree for each message a plugin decorates.
    Message,
    /// A question a plugin asks, over the window until it's answered or
    /// dismissed. One per plugin: opening another replaces it.
    Dialog,
    /// What a plugin adds to the open person's profile card.
    ProfileBadges,
    /// Rows a plugin adds to a message's menu, each a button of its tree.
    MenuMessage,
    /// Rows a plugin adds to a person's menu.
    MenuUser,
    /// A section of its own on a person's card and full profile.
    ProfileSection,
    /// Buttons in the voice panel over the account, while in a call.
    VoicePanel,
    /// Buttons in a call's own controls, apart from Icebreak's.
    CallActions,
    /// A tab of its own in the emoji and sticker picker.
    PickerTab,
    /// The plugin's own page under Settings → Plugins.
    SettingsPage,
    /// What a plugin draws in place of the sidebar's banner, which its
    /// manifest replaces (`ui.parts.replace`). Until it draws, Icebreak's own
    /// shows.
    SidebarBanner,
    /// In place of the account's name and picture over the voice panel.
    AccountIdentity,
    /// In place of the welcome at the top of a conversation's history.
    TimelineIntro,
    /// Over the account, always shown, in or out of a call: a small player,
    /// a status, buttons.
    AccountPanel,
    /// A side panel of the plugin's own beside the conversation, where a
    /// thread or the member list shows, with its name and a close button
    /// over it: one plugin's at a time.
    Aside,
    /// The channel list's rows and the people under a voice channel, which a
    /// plugin marks with `ui.mark_row` rather than draws a tree in: badges,
    /// a tooltip, buttons, or a row kept out of the list. Its buttons' presses
    /// come from this slot.
    ChannelRows,
    /// A section of its own on the friends list's Add Friend page, under
    /// the username's box.
    FriendsAdd,
    /// A plugin's tab strip over (or under) the conversation, set with
    /// `ui.set_tabs` rather than drawn as a tree: the window draws its tabs
    /// as its own, and the plugin hears `tab_select`, `tab_close`,
    /// `tab_reorder` and `tab_add`. One plugin's at a time.
    Tabs,
    /// A plugin's column between the rail and the channel list, set with
    /// `ui.set_column`: folders, servers and the plugin's own tiles, drawn
    /// as the rail's. One plugin's at a time.
    Column,
    /// Icon buttons in the head of the pane beside the conversation while it
    /// shows a room in split view (`ui.open_beside`), before its More: Swap
    /// sides, say. Their presses come from this slot, about that room.
    AsideHeader,
}

impl Slot {
    pub const ALL: [Self; 24] = [
        Self::Banner,
        Self::Toast,
        Self::Composer,
        Self::HoverBar,
        Self::Message,
        Self::Dialog,
        Self::ProfileBadges,
        Self::MenuMessage,
        Self::MenuUser,
        Self::ProfileSection,
        Self::VoicePanel,
        Self::CallActions,
        Self::PickerTab,
        Self::SettingsPage,
        Self::SidebarBanner,
        Self::AccountIdentity,
        Self::TimelineIntro,
        Self::AccountPanel,
        Self::Aside,
        Self::ChannelRows,
        Self::FriendsAdd,
        Self::Tabs,
        Self::Column,
        Self::AsideHeader,
    ];

    /// Its name, as a plugin and its input name it.
    pub const fn id(self) -> &'static str {
        match self {
            Self::Banner => "banner",
            Self::Toast => "toast",
            Self::Composer => "composer",
            Self::HoverBar => "message.actions",
            Self::Message => "message",
            Self::Dialog => "dialog",
            Self::ProfileBadges => "profile.badges",
            Self::MenuMessage => "menu.message",
            Self::MenuUser => "menu.user",
            Self::ProfileSection => "profile.section",
            Self::VoicePanel => "voice.panel",
            Self::CallActions => "call.actions",
            Self::PickerTab => "picker.tab",
            Self::SettingsPage => "settings.page",
            Self::SidebarBanner => "sidebar.banner",
            Self::AccountIdentity => "account.identity",
            Self::TimelineIntro => "timeline.intro",
            Self::AccountPanel => "account.panel",
            Self::Aside => "aside",
            Self::ChannelRows => "channel.rows",
            Self::FriendsAdd => "friends.add",
            Self::Tabs => "tabs",
            Self::Column => "rail.column",
            Self::AsideHeader => "aside.header",
        }
    }

    /// The built-in part this slot draws in place of, for the three a plugin
    /// may replace.
    pub fn replaces(self) -> Option<crate::ui::Part> {
        match self {
            Self::SidebarBanner => Some(crate::ui::Part::SidebarBanner),
            Self::AccountIdentity => Some(crate::ui::Part::AccountIdentity),
            Self::TimelineIntro => Some(crate::ui::Part::TimelineIntro),
            _ => None,
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|slot| slot.id() == id)
    }

    /// A person's profile shows it: each plugin keeps one drawing per person
    /// (`Tree::subject`), and one with no person for everyone else.
    pub const fn per_person(self) -> bool {
        matches!(self, Self::ProfileBadges | Self::ProfileSection)
    }

    /// A plugin keeps several drawings in it, each by its `Tree::subject`:
    /// one per person in a profile slot, one per toast in the toast slot
    /// (and one with no subject, a profile's for everyone or a toast tree the
    /// plugin drew itself).
    pub const fn keyed(self) -> bool {
        self.per_person() || matches!(self, Self::Toast)
    }

    /// The most drawings with a subject one plugin keeps in a [`keyed`]
    /// slot: the oldest goes past it.
    ///
    /// [`keyed`]: Self::keyed
    pub const fn most_keyed(self) -> usize {
        match self {
            Self::Toast => TOASTS_EACH,
            _ => icebreak_plugin_api::call::SetSlot::PEOPLE,
        }
    }

    /// It draws only a plugin's buttons, in a row (or a menu) of Icebreak's
    /// own.
    pub const fn buttons_only(self) -> bool {
        matches!(
            self,
            Self::Composer
                | Self::HoverBar
                | Self::MenuMessage
                | Self::MenuUser
                | Self::VoicePanel
                | Self::CallActions
                | Self::AsideHeader
        )
    }

    /// How large a tree it takes: the surfaces a person reads at length take
    /// a page's, the rest a small one's.
    pub const fn limits(self) -> Limits {
        match self {
            Self::Banner
            | Self::Dialog
            | Self::ProfileSection
            | Self::PickerTab
            | Self::Aside
            | Self::FriendsAdd
            | Self::SettingsPage => Limits::PAGE,
            _ => Limits::SMALL,
        }
    }

    /// The most buttons one plugin keeps in a slot of buttons: the rest of a
    /// tree is dropped, so no plugin crowds out Icebreak's own or another's.
    pub const fn buttons_each(self) -> usize {
        match self {
            Self::MenuMessage | Self::MenuUser => 4,
            Self::HoverBar | Self::CallActions => 2,
            _ => 3,
        }
    }

    /// The most plugins drawn in it at once, the first to draw first; the
    /// others' trees wait until one of those goes.
    pub const fn most_plugins(self) -> usize {
        match self {
            // Every toast is listed; the window shows as many as the person
            // chose and counts the rest.
            Self::Toast => usize::MAX,
            Self::Dialog => 3,
            Self::Banner | Self::ProfileBadges | Self::ProfileSection | Self::FriendsAdd => 4,
            Self::HoverBar | Self::CallActions | Self::AccountPanel => 2,
            // The pane's head has room for two plugins' buttons beside its
            // name and its own three.
            Self::AsideHeader => 2,
            Self::PickerTab => 4,
            // One page per plugin, which only its own page shows.
            Self::SettingsPage => usize::MAX,
            // A part has one replacement: the plugin that replaces it.
            Self::SidebarBanner | Self::AccountIdentity | Self::TimelineIntro => 1,
            // One side panel shows, as one thread does; the next waits.
            Self::Aside => 1,
            // One strip, one column: the first plugin to set one.
            Self::Tabs | Self::Column => 1,
            _ => 4,
        }
    }
}

/// What the plugin runtime asks of the interface, which reaches the
/// application as `Event::PluginSlot`. A plugin is named by its id.
#[derive(Clone, Debug, PartialEq)]
#[allow(
    clippy::large_enum_variant,
    reason = "one output crosses at a time, moved and not kept"
)]
pub enum Output {
    SetSlot {
        plugin: String,
        slot: Slot,
        tree: Tree,
    },
    ClearSlot {
        plugin: String,
        slot: Slot,
        /// A profile slot's person, or all of the plugin's drawings there.
        subject: Option<String>,
    },
    /// What a plugin draws under a message, by the message's id; `None`
    /// takes it away. The runtime decorates again a message that's edited.
    /// `hide` is what the plugin asked be kept out of sight.
    Decorate {
        plugin: String,
        message: String,
        tree: Option<Tree>,
        hide: Hidden,
        /// The line under the text and the styles over its words, checked.
        inline: Inline,
    },
    /// What a plugin puts beside a person's name in the member list; `None`
    /// takes it away. It is answered for the rows on screen as the list scrolls,
    /// so the parent keeps it until the list's snapshot changes.
    MemberBadge {
        plugin: String,
        member: String,
        badge: Option<Badge>,
    },
    /// What a plugin puts on a server, a folder, the DM home, one of its rail
    /// buttons or a friend's row (`places.rs`); `None` takes it away.
    MarkPlace {
        plugin: String,
        kind: crate::places::PlaceKind,
        id: String,
        mark: Option<crate::places::PlaceMark>,
    },
    /// Takes away a plugin's marks on one place, one list, or every list.
    ClearPlaces {
        plugin: String,
        kind: Option<crate::places::PlaceKind>,
        id: Option<String>,
    },
    /// What a plugin asks of Icebreak's own surfaces (`prefs.rs`).
    Pref {
        plugin: String,
        pref: crate::prefs::Pref,
    },
    /// What a plugin puts on a row of the channel list (`person` none) or on
    /// someone's row under a voice channel; `None` takes it away.
    MarkRow {
        plugin: String,
        room: String,
        person: Option<String>,
        mark: Option<RowMark>,
    },
    /// Takes away what a plugin marked on one room's rows, or on every row.
    ClearRows {
        plugin: String,
        room: Option<String>,
    },
}

/// How many rows plugins may mark at once, all of them together: more rows
/// than a large server lists with its voice channels full, and a bound on
/// what a plugin that marks in a loop holds in the window's memory.
pub const ROW_MARKS: usize = 4096;

/// What a plugin puts on one row of the channel list: badges after the name,
/// as a member's, words for a tooltip, icon buttons shown under the pointer,
/// whether the row is kept out of the list, and where a DM sorts in the DM
/// list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RowMark {
    pub badges: Vec<Badge>,
    pub tooltip: String,
    pub hidden: bool,
    pub buttons: Vec<RowButton>,
    /// Where a DM's row sorts on the DM home, lowest first; DMs no plugin
    /// orders keep Icebreak's order after them.
    pub order: Option<i32>,
    /// The name shown in place of the room's, or a category's.
    pub name: Option<String>,
    /// Words under a DM's name, in place of what the person is up to.
    pub line: Option<String>,
    /// The colour the row's or a category's name is drawn in, `0xRRGGBB`.
    pub colour: Option<u32>,
    /// Drawn as a muted channel's row is.
    pub muted: bool,
    /// The heading a DM's row is grouped under on the DM home.
    pub section: Option<String>,
    /// The colour that heading is drawn in, `0xRRGGBB`.
    pub section_colour: Option<u32>,
}

impl RowMark {
    /// A mark that shows nothing, which is a mark taken away.
    pub fn is_empty(&self) -> bool {
        self.badges.is_empty()
            && self.tooltip.is_empty()
            && !self.hidden
            && self.buttons.is_empty()
            && self.order.is_none()
            && self.name.is_none()
            && self.line.is_none()
            && self.colour.is_none()
            && !self.muted
            && self.section.is_none()
            && self.section_colour.is_none()
    }
}

/// An icon button on a marked row; `icon` is one of `ui::ICONS` or empty, and
/// `label` is its tooltip, or the button's words without an icon.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RowButton {
    pub id: String,
    pub icon: String,
    pub label: String,
}

/// One plugin's mark on one row, by the plugin's place in the names.
#[derive(Clone, Debug, PartialEq)]
struct Marked {
    plugin: usize,
    person: Option<String>,
    mark: RowMark,
}

/// How many messages' decorations are kept, the least recently decorated
/// going first; a message decorated again comes back when it's on screen.
pub const DECORATIONS: usize = 512;

/// How many people's badges are kept, the least recently asked about going
/// first: a scroll through a large server asks for each row once.
pub const BADGES: usize = 640;

/// How many plugins may badge one person. A name has room for a few, and the
/// rest of the list stays readable.
pub const BADGES_PER_MEMBER: usize = 3;

/// How many characters a badge may show: enough for a mark, not for a sentence.
const BADGE_CHARS: usize = 16;

/// A badge a plugin puts beside a person's name: a few characters and a tone,
/// not a widget tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Badge {
    pub text: String,
    pub tone: Tone,
    /// Its own colour, `0xRRGGBB`, in place of the tone's, and its words'.
    pub colour: Option<u32>,
    pub text_colour: Option<u32>,
    pub look: icebreak_plugin_api::message::BadgeLook,
    /// One of `ui::ICONS`, or empty.
    pub icon: String,
    /// Pictures after its words, each with its own words on hover.
    pub images: Vec<icebreak_plugin_api::message::BadgePicture>,
    /// What it says on hover, before whose plugin it is; empty for none.
    pub tooltip: String,
    /// The same plugin's next badges, drawn after it.
    pub also: Vec<Badge>,
}

/// The most badges one answer carries, itself and the `also` after it.
pub const BADGES_PER_ANSWER: usize = 5;

#[cfg(test)]
mod tests;
