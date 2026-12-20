//! A Discord channel's or category's settings, as Discord's client shows
//! (the behaviour is in the admin area; this file holds the types)

use super::*;
use crate::chat::{
    ChannelKind, ChannelOverwrite, ChannelSettings, MarkKind, OverwriteChange, Permission,
    RoleMember,
};
pub use overwrites::{OverwriteConfirm, OverwriteRules, OverwriteState, Overwrites};

pub mod overwrites;
pub mod permissions;

/// The bit of Manage Permissions, which a channel's overwrites call
/// Discord's Manage Roles.
pub const MANAGE_ROLES: u32 = 28;
pub const VIEW_CHANNEL: u64 = 1 << 10;
pub const CONNECT: u64 = 1 << 20;

/// A page of a channel's settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChannelSection {
    #[default]
    Overview,
    Permissions,
}

/// A Discord channel's or category's settings, while they're open.
#[derive(Clone, Debug)]
pub struct ChannelSettingsScreen {
    /// Its room id.
    pub room: String,
    /// The server's id.
    pub server: String,
    pub kind: ChannelKind,
    pub section: ChannelSection,
    /// Overview's settings as Discord has them, and the draft; none while
    /// Discord sends the channel's settings.
    pub overview: Option<(ChannelSettings, ChannelSettings)>,
    /// Overview offers Region Override: a voice channel's, not a stage's,
    /// as Discord's client has it.
    pub region_override: bool,
    pub region_picker: bool,
    pub permissions: Overwrites,
    /// Discord is taking a change.
    pub saving: bool,
    pub error: Option<String>,
    /// How many times leaving was refused for unsaved changes.
    pub nudge: u32,
}

/// What a channel's settings were given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChannelInput {
    Section(ChannelSection),
    /// Overview's fields: the name, topic, slowmode in seconds, and age
    /// restriction.
    Name(String),
    Topic(String),
    Slowmode(u32),
    Nsfw(bool),
    ToggleRegionPicker,
    Region(Option<String>),
    /// Shows a role's or member's overwrite, by its id.
    Select(String),
    /// Sets a permission, by its bit number, in the shown overwrite.
    Set(u32, OverwriteState),
    /// Makes the channel private, or not.
    Private(bool),
    /// Opens the picker of roles and members to add, or closes it.
    Adding(bool),
    /// Members whose names start with this, for the picker.
    FindMembers(String),
    /// Adds a role, or a member with their name, at once.
    Add(String, Option<RoleMember>),
    /// Asks before taking the shown overwrite off.
    Remove,
    /// Asks before giving the channel its category's overwrites.
    Sync,
    Confirm,
    Cancel,
    Undo,
    Save,
    Close,
    /// Delete Channel, last in the sidebar: closes the settings and asks
    /// to delete the channel, as Discord's does.
    Delete,
}

impl ChannelSettingsScreen {
    /// Whether a page's draft differs from what Discord has.
    pub fn changed(&self) -> bool {
        self.overview_change().is_some() || self.permissions.changed()
    }

    /// Overview's draft, cleaned up as Discord would take it, if it changed.
    pub fn overview_change(&self) -> Option<ChannelSettings> {
        let (original, draft) = self.overview.as_ref()?;
        let draft = ChannelSettings {
            name: channel_name(&draft.name, self.kind),
            ..draft.clone()
        };
        (draft != *original).then_some(draft)
    }

    /// Why Overview's draft can't be saved as it is.
    pub fn problem(&self) -> Option<String> {
        let (_, draft) = self.overview.as_ref()?;
        let name = channel_name(&draft.name, self.kind);
        if name.is_empty() {
            return Some(crate::i18n::tr("Give it a name.").into());
        }
        if name.chars().count() > places::CHANNEL_NAME_LIMIT {
            return Some(format!(
                "Names can be up to {} characters.",
                places::CHANNEL_NAME_LIMIT
            ));
        }
        if draft.topic.chars().count() > places::CHANNEL_TOPIC_LIMIT {
            return Some(format!(
                "Topics can be up to {} characters.",
                places::CHANNEL_TOPIC_LIMIT
            ));
        }
        None
    }

    /// Whether the draft may be saved.
    pub fn ready(&self) -> bool {
        !self.saving && self.problem().is_none()
    }
}

/// A channel's name as Discord keeps it: trimmed, and for a text channel
/// lowercase with dashes for spaces.
pub fn channel_name(name: &str, kind: ChannelKind) -> String {
    let name = name.trim();
    if kind == ChannelKind::Text {
        name.to_lowercase()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join("-")
    } else {
        name.to_owned()
    }
}
