//! The menus of Discord servers, their categories and their channels: what
//! (the behaviour is in the admin area; this file holds the types)

use super::*;
use icebreak_model::chat::ServerPrivacy;
use icebreak_model::chat::{ChannelKind, ChannelSettings};

pub use icebreak_model::chat::ListedCategory;

/// The server menu's choices its header's dropdown lists, in its order.
pub const HEADER: [MenuChoice; 15] = [
    MenuChoice::ServerBoost,
    MenuChoice::Invite,
    MenuChoice::ServerSettings,
    MenuChoice::CreateChannel,
    MenuChoice::CreateCategory,
    MenuChoice::CreateEvent,
    MenuChoice::AppDirectory,
    MenuChoice::ServerNotifications,
    MenuChoice::ServerPrivacy,
    MenuChoice::EditServerProfile,
    MenuChoice::ShowAllChannels,
    MenuChoice::HideMuted,
    MenuChoice::ReportServer,
    MenuChoice::LeaveServer,
    MenuChoice::CopyServerInfo,
];

/// A Discord server's privacy settings dialog: DMs, message requests,
/// activity status, and activity joining.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerPrivacyDialog {
    /// The server's id (`discord:{guild}`) and name.
    pub server: String,
    pub name: String,
    pub privacy: ServerPrivacy,
    pub saving: bool,
    pub error: Option<String>,
}

/// The dialog that makes a server's scheduled event: the window keeps what's
/// typed and picked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewEventDialog {
    pub server: String,
    pub name: String,
    /// The channels it can happen in: each one's room id, its name, and
    /// whether it's a stage.
    pub channels: Vec<(String, String, bool)>,
    pub saving: bool,
    pub error: Option<String>,
}

/// A rail folder's settings, as they stand when the dialog opens: the window
/// keeps what's typed and picked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderDialog {
    /// The folder's id, such as `discord-folder:7`.
    pub folder: String,
    pub name: Option<String>,
    pub color: Option<u32>,
    /// Its servers' names, which name it while it has none of its own.
    pub placeholder: String,
}

/// The longest name a folder takes.
pub const FOLDER_NAME_LIMIT: usize = 100;

/// Asks before leaving a Discord server or group DM.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeaveDialog {
    /// The server's or group's id and name.
    pub place: String,
    pub name: String,
    /// A group DM, which its dialog offers to leave `silent`ly, without
    /// telling its other members.
    pub group: bool,
    pub silent: bool,
    pub leaving: bool,
    pub error: Option<String>,
}

/// The slowmodes Discord's channel settings offer, in seconds: off, then
/// 5 seconds to 6 hours.
pub const SLOWMODES: [u32; 14] = [
    0, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200, 21_600,
];
/// The longest name and topic Discord's channel settings take.
pub const CHANNEL_NAME_LIMIT: usize = 100;
pub const CHANNEL_TOPIC_LIMIT: usize = 1024;

/// A dialog that makes, changes or deletes a Discord channel or category.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChannelDialog {
    pub ask: ChannelAsk,
    /// The server's id and name.
    pub server: String,
    pub server_name: String,
    /// The name of what it's about: the channel or category, or for one to
    /// make, the category it goes in; empty for none.
    pub name: String,
    /// What it makes, changes or deletes.
    pub kind: ChannelKind,
    /// The server is a Community server, which has more kinds of channels.
    pub community: bool,
    /// Its settings as they stand; none while Discord sends them.
    pub settings: Option<ChannelSettings>,
    pub saving: bool,
    pub error: Option<String>,
}

/// What a [`ChannelDialog`] does, with the room id of the channel or
/// category it's about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChannelAsk {
    /// Make one, inside this category, if any.
    Create {
        parent: Option<String>,
    },
    /// Make a copy of this channel.
    Duplicate(String),
    EditThread(String),
    EditThreadTags(String),
    ArchiveThread {
        room: String,
        archived: bool,
    },
    Delete(String),
}

/// How long an invite lasts, in seconds, as Discord's invite dialog offers:
/// 30 minutes, an hour, 6 and 12 hours, a day, 7 days, and for good.
pub const INVITE_AGES: [u32; 7] = [1800, 3600, 21_600, 43_200, 86_400, 604_800, 0];
/// How many times an invite works, any number first.
pub const INVITE_USES: [u32; 7] = [0, 1, 5, 10, 25, 50, 100];
/// What a new invite dialog's link starts with, as in Discord: 7 days, any
/// number of times.
pub const FIRST_INVITE: (u32, u32) = (604_800, 0);

/// An invite dialog: where it invites to, and the link Discord made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InviteDialog {
    /// The server's name.
    pub server: String,
    /// The channel the link lands people in, by its room id, and its name.
    pub room: String,
    pub channel: String,
    pub voice: bool,
    /// How long the link lasts, in seconds, 0 for good, and how many times
    /// it works, 0 for any number.
    pub max_age: u32,
    pub max_uses: u32,
    /// The link, once Discord made it.
    pub link: Option<String>,
    pub making: bool,
    /// The friends it was sent to from the dialog, and whether Discord has
    /// taken it yet.
    pub invited: Vec<(String, bool)>,
    pub error: Option<String>,
}
