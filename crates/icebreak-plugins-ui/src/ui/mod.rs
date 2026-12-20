//! What plugins change in Icebreak's interface, as data: the `ui` section of
//! a manifest and the rows it adds to menus, checked against what Icebreak
//! lets a plugin name, and the widget trees a plugin draws in its slots.
//!
//! A plugin can only name a change Icebreak lists here. Each list is closed,
//! so whatever isn't on one, such as a permission dialog, the composer's send
//! button or a call's mute, has no name to address. The enabled plugins'
//! changes come together in one [`UiOverrides`], which is `None` while no
//! plugin changes anything, so the interface tests one `Option` where a
//! change could apply. See `docs/plugins/interface.md`.

use std::{collections::BTreeMap, sync::Arc};

use serde::Deserialize;

use icebreak_plugin_api::manifest::{self, PartDecl};

use super::{Manifest, slots::Slot};

mod cell;
mod check_cell;
mod kind;
mod plugin_name;
mod size;

pub use cell::*;
use check_cell::*;
pub use kind::*;
pub use plugin_name::*;
pub use size::*;

/// The most characters a label, a row's text or a plugin's name can have.
pub const LABEL_CHARS: usize = 64;

/// The most changes to built-in UI one plugin makes, and the most rows it
/// adds to menus.
pub const CHANGES: usize = 64;

/// The most rows and cells together in one widget tree, unless its slot
/// allows more ([`Limits`]); a list's item and a table's cell count as one.
pub const TREE_NODES: usize = 64;

/// The most rows and cells the larger surfaces take: a banner, a dialog, a
/// profile section, a picker's tab and a plugin's settings page.
pub const PAGE_NODES: usize = 256;

/// How deep containers nest: a section inside a tab inside a section, and no
/// further. The tree's own rows are the first level.
pub const TREE_DEPTH: usize = 4;

/// The most tabs one `tabs` cell has.
pub const TABS: usize = 8;

/// The most columns a grid lays its cells in, and a table has.
pub const COLUMNS: usize = 8;

/// The icons a button may name, which Icebreak draws from its own set so a
/// plugin's button looks like the ones beside it.
pub const ICONS: [&str; 76] = [
    "previous",
    "play",
    "shuffle",
    "repeat",
    "repeat-one",
    "pause",
    "next",
    "stop",
    "volume",
    "volume-off",
    "music",
    "star",
    "bell",
    "pin",
    "link",
    "download",
    "refresh",
    "search",
    "settings",
    "inbox",
    "users",
    "user",
    "message",
    "image",
    "clock",
    "eye",
    "eye-off",
    "shield",
    "file",
    "sticker",
    "gif",
    "trash",
    "copy",
    "pencil",
    "plus",
    "check",
    "close",
    "mic",
    "hash",
    "palette",
    "history",
    "ban",
    "at",
    "calendar",
    "globe",
    "smile",
    "forward",
    "bell-off",
    "pin-off",
    "folder",
    "headphones",
    "mic-off",
    "crown",
    "gamepad",
    "platform-desktop",
    "platform-web",
    "platform-mobile",
    "platform-console",
    "platform-vr",
    "lock",
    "reply",
    "translate",
    "bold",
    "italic",
    "strikethrough",
    "code",
    "pencil-off",
    "text-case",
    "bot",
    "sparkles",
    "chevron-left",
    "chevron-right",
    "id",
    "external",
    "chain",
    "arrows-left-right",
];

/// The most characters a tooltip says.
pub const TOOLTIP_CHARS: usize = 256;

/// The most bytes of text in one cell; longer text is cut.
pub const NODE_TEXT: usize = 4096;

/// The capability a manifest declares to use its `ui` section.
pub const MODIFY: &str = "ui.modify";

/// The menus a plugin can name: a closed list, of which Icebreak applies
/// changes to those it has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    Message,
    User,
    UserProfile,
    Channel,
    Thread,
    GroupDm,
    Dm,
    Server,
    ServerHeader,
    Role,
    Emoji,
    Sticker,
    Image,
    Stream,
    Game,
    ForumTag,
    Composer,
    Attach,
    Folder,
    Category,
    VoiceMessage,
    Tab,
}

impl Target {
    /// Whether a row named for `self` belongs on the menu `shown`: its own,
    /// and a `group_dm` row on a one-to-one DM's too, as every DM's menu was
    /// `group_dm` before `dm` came (a row for groups alone says
    /// `"when": { "dm": false }`).
    pub fn covers(self, shown: Target) -> bool {
        self == shown || (self == Target::GroupDm && shown == Target::Dm)
    }
}

/// When a menu row applies: each field given must match, and an empty one
/// always does. The fields are a closed set, not an expression language.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct When {
    #[serde(default)]
    pub network: Option<NetworkName>,
    /// The menu is about this account, or its own message.
    #[serde(default)]
    pub own: Option<bool>,
    /// The menu is about a one-to-one conversation, or someone in one.
    #[serde(default)]
    pub dm: Option<bool>,
    #[serde(default)]
    pub has_attachment: Option<bool>,
    /// The message shows link previews or bots' embeds.
    #[serde(default)]
    pub has_embeds: Option<bool>,
    /// The conversation the menu is about is a voice channel.
    #[serde(default)]
    pub voice: Option<bool>,
    #[serde(default)]
    pub is_bot: Option<bool>,
    /// The person the menu is about has the role with this id.
    #[serde(default)]
    pub role: Option<String>,
    /// A Discord permission the account holds where the menu is, by its
    /// name (`icebreak_plugin_api::manifest::PERMISSIONS`).
    #[serde(default)]
    pub permission: Option<String>,
    /// One of the plugin's own settings: the row shows only while it holds.
    /// The window tests it when it builds the plugin's changes, which a
    /// change to the settings makes it do again ([`When::setting_holds`]).
    #[serde(default)]
    pub setting: Option<Box<icebreak_plugin_api::manifest::SettingTest>>,
}

/// A network as a manifest names it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetworkName {
    #[default]
    Matrix,
    Discord,
}

/// What a menu is about, for [`When`] to test.
#[derive(Clone, Copy, Debug, Default)]
pub struct Subject<'a> {
    pub network: NetworkName,
    pub own: bool,
    pub dm: bool,
    pub has_attachment: bool,
    pub has_embeds: bool,
    pub voice: bool,
    pub is_bot: bool,
    pub roles: &'a [String],
    /// The Discord permissions the account holds where the menu is, by
    /// their names, for `when.permission`.
    pub granted: &'a [&'static str],
}

impl When {
    /// Whether the setting test holds against the plugin's settings, as
    /// `settings.get` reads them; a row without one always does. A setting
    /// the plugin doesn't have fails every test but `empty`.
    pub fn setting_holds(&self, values: &serde_json::Value) -> bool {
        let Some(test) = &self.setting else {
            return true;
        };
        let value = values.get(&test.setting);
        let empty = |value: Option<&serde_json::Value>| match value {
            None | Some(serde_json::Value::Null) => true,
            Some(serde_json::Value::String(text)) => text.is_empty(),
            Some(serde_json::Value::Array(rows)) => rows.is_empty(),
            Some(_) => false,
        };
        if let Some(wanted) = &test.is {
            return value == Some(wanted);
        }
        if let Some(unwanted) = &test.not {
            return value.is_some_and(|value| value != unwanted);
        }
        if let Some(any) = &test.any {
            return value.is_some_and(|value| any.contains(value));
        }
        if let Some(wanted) = test.empty {
            return empty(value) == wanted;
        }
        true
    }

    pub fn matches(&self, subject: &Subject<'_>) -> bool {
        let network = self
            .network
            .is_none_or(|network| subject.network == network);
        network
            && self.own.is_none_or(|own| own == subject.own)
            && self.dm.is_none_or(|dm| dm == subject.dm)
            && self
                .has_attachment
                .is_none_or(|has| has == subject.has_attachment)
            && self.has_embeds.is_none_or(|has| has == subject.has_embeds)
            && self.voice.is_none_or(|voice| voice == subject.voice)
            && self.is_bot.is_none_or(|bot| bot == subject.is_bot)
            && self
                .role
                .as_ref()
                .is_none_or(|role| subject.roles.contains(role))
            && self
                .permission
                .as_deref()
                .is_none_or(|wanted| subject.granted.contains(&wanted))
    }
}

/// A part of the interface a plugin can hide or replace, by its ID. Each
/// was checked by hand: its neighbours close the gap it leaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Part {
    /// The banner at the top of the channel list.
    SidebarBanner,
    /// Who's typing, above the composer.
    TimelineTyping,
    /// The message hover bar's buttons.
    MessageReply,
    MessageReact,
    MessageMore,
    /// The name and status beside the account's avatar, not its microphone
    /// and deafen buttons.
    AccountIdentity,
    /// The welcome block at the start of a channel's history.
    TimelineIntro,
    /// The composer's own buttons: GIFs, stickers and emoji after the field,
    /// and the + (attach and more) before it. Its field and Send stay.
    ComposerGif,
    ComposerSticker,
    ComposerEmoji,
    ComposerPlus,
    /// The window's panes, for a plugin that folds the window down to the
    /// conversation (CollapsibleUI): the server rail, the channel list, the
    /// conversation's header and the account panel. Mute and deafen keep
    /// their shortcuts without the panel; the plugin turning off, or its look
    /// turned off on its page, brings every pane back.
    Rail,
    Sidebar,
    Header,
    AccountPanel,
    /// The member list beside the conversation; its header button stays,
    /// and does nothing while it's hidden.
    Members,
}

impl Part {
    pub const ALL: [Self; 16] = [
        Self::SidebarBanner,
        Self::TimelineTyping,
        Self::MessageReply,
        Self::MessageReact,
        Self::MessageMore,
        Self::AccountIdentity,
        Self::TimelineIntro,
        Self::ComposerGif,
        Self::ComposerSticker,
        Self::ComposerEmoji,
        Self::ComposerPlus,
        Self::Rail,
        Self::Sidebar,
        Self::Header,
        Self::AccountPanel,
        Self::Members,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::SidebarBanner => "sidebar.banner",
            Self::TimelineTyping => "timeline.typing",
            Self::MessageReply => "message.actions.reply",
            Self::MessageReact => "message.actions.react",
            Self::MessageMore => "message.actions.more",
            Self::AccountIdentity => "account.identity",
            Self::TimelineIntro => "timeline.intro",
            Self::ComposerGif => "composer.gif",
            Self::ComposerSticker => "composer.sticker",
            Self::ComposerEmoji => "composer.emoji",
            Self::ComposerPlus => "composer.plus",
            Self::Rail => "rail",
            Self::Sidebar => "sidebar",
            Self::Header => "header",
            Self::AccountPanel => "account.panel",
            Self::Members => "members",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|part| part.id() == id)
    }

    /// What the review dialog and a plugin's page call it.
    pub const fn words(self) -> &'static str {
        match self {
            Self::SidebarBanner => "the channel list's banner",
            Self::TimelineTyping => "the typing indicator",
            Self::MessageReply => "a message's Reply button",
            Self::MessageReact => "a message's Add Reaction button",
            Self::MessageMore => "a message's More button",
            Self::AccountIdentity => "your name in the account panel",
            Self::TimelineIntro => "a channel's welcome",
            Self::ComposerGif => "the composer's GIF button",
            Self::ComposerSticker => "the composer's sticker button",
            Self::ComposerEmoji => "the composer's emoji button",
            Self::ComposerPlus => "the composer's + button",
            Self::Rail => "the server rail",
            Self::Sidebar => "the channel list",
            Self::Header => "the conversation's header",
            Self::AccountPanel => "the account panel",
            Self::Members => "the member list",
        }
    }

    pub const fn hideable(self) -> bool {
        !matches!(self, Self::AccountIdentity | Self::TimelineIntro)
    }

    pub const fn replaceable(self) -> bool {
        matches!(
            self,
            Self::SidebarBanner | Self::AccountIdentity | Self::TimelineIntro
        )
    }

    /// Its bit in a set of parts, as [`UiOverrides::hides`] keeps them.
    pub const fn bit(self) -> u16 {
        1 << self as u16
    }
}

/// Names a plugin might try for parts no plugin can touch, refused as such
/// rather than as parts that no longer exist.
const PROTECTED_PARTS: [&str; 12] = [
    "account.mute",
    "account.deafen",
    "account.logout",
    "call.",
    "voice.",
    "composer.input",
    "composer.send",
    "plugins.",
    "dialog.",
    "login.",
    "security.",
    "link.confirm",
];

#[cfg(test)]
mod tests;
