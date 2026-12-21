use super::*;

/// One of `servers.list`' answers: a server the account is in.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerView {
    pub id: String,
    pub name: String,
    /// The address of its icon, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// The account muted the whole server.
    pub muted: bool,
    /// Its channels and categories the account muted, by id, now.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub muted_channels: Vec<String>,
    /// What the account may do there, Discord's bit field as a decimal
    /// string: its roles' permissions together (every bit for the owner or an
    /// administrator), none while it is timed out; a channel's overwrites
    /// aren't in it.
    #[serde(default)]
    pub permissions: String,
    /// Its channels this account hasn't read, counted as its rail icon
    /// counts them (a channel says 1 for any, as Discord says whether, not
    /// how many), and the messages there that mention it, as the badge on
    /// its icon counts them; each left out at none, and counted whether or
    /// not the server is muted (a muted server's icon shows neither).
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub unread: u64,
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub mentions: u64,
}

pub(super) fn is_zero_u64(value: &u64) -> bool {
    *value == 0
}

/// One of `people.friends`' or `people.blocked`' answers.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelationView {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    /// The address of their avatar.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub avatar: String,
    /// When the friendship began, in Unix milliseconds: Discord's
    /// relationship `since`, for a friend when Discord sent it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<u64>,
}

/// `settings.set`: one of the plugin's own settings, as its manifest declares
/// it, checked as the settings page checks what the person types.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SettingSet {
    pub key: String,
    pub value: Value,
}

/// `messages.retain_style`: how a kept deleted message is drawn, any of these
/// together; one left out stays as it was.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RetainStyle {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub red_text: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub red_ground: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strike: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub faded: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<bool>,
}

/// `servers.details`: a server, by its id or `rooms.list`'s server id.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServerDetails {
    pub server: String,
}

/// `servers.details`' answer: what the server has, as the account sees it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerDetailsView {
    pub roles: Vec<RoleView>,
    pub emojis: Vec<ServerEmojiView>,
    pub stickers: Vec<ServerStickerView>,
    /// What the account may do there, Discord's bit field as a decimal
    /// string: its roles' permissions together (every bit for the owner or an
    /// administrator), none while it is timed out; a channel's overwrites
    /// aren't in it.
    #[serde(default)]
    pub permissions: String,
    /// Who owns it, when it was made, how many are in it and the rest a
    /// server's info shows.
    #[serde(flatten)]
    pub about: ServerAbout,
}

/// A server's role, highest first.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleView {
    pub id: String,
    pub name: String,
    /// Its RGB colour, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<u32>,
    /// The address of its icon, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    pub position: i64,
    /// Its permissions, Discord's bit field as a decimal string.
    pub permissions: String,
    pub mentionable: bool,
    /// A bot's or an integration's own role.
    pub managed: bool,
}

/// A server's emoji.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerEmojiView {
    pub id: String,
    pub name: String,
    pub animated: bool,
    /// The address `media.get` reads it by.
    pub url: String,
    pub available: bool,
}

/// A server's sticker.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerStickerView {
    pub id: String,
    pub name: String,
    /// Discord's `format_type`: 1 PNG, 2 APNG, 3 Lottie, 4 GIF.
    pub format: u64,
    pub url: String,
}

/// One of `people.badges`' answers: a badge as Discord's profile gives it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BadgeView {
    pub id: String,
    /// What it says on hover.
    pub description: String,
    /// The address of its picture.
    pub icon: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
}

/// `ui.open_profile`: a person's full profile, as a click on their name opens
/// it, optionally in a server the account is in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpenProfile {
    pub person: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
}

/// One place in the rail's server list: a folder and its servers, or one
/// server outside any (`folder` none), as `servers.folders` answers it and
/// `servers.arrange` takes it. Servers are named as `servers.list` names them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RailEntry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<FolderView>,
    pub servers: Vec<String>,
}

/// A folder of servers: its id (`discord-folder:<n>`; none for one
/// `servers.arrange` makes), its name, none for the servers' names, its
/// colour, `#rrggbb`, none for Discord's default, and whether it is open.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FolderView {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<String>,
    /// Whether the folder is open in the rail, as `servers.folders` answers
    /// it; `servers.arrange` ignores it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open: Option<bool>,
}

/// `servers.arrange`: the whole list, in order.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArrangeServers {
    pub entries: Vec<RailEntry>,
}

impl ArrangeServers {
    /// The longest folder name Discord keeps.
    pub const NAME_CHARS: usize = 100;
}

/// `discord.moderate`: what to do to whom, in which server. `action` is one
/// of [`Moderate::ACTIONS`]; `minutes` is a timeout's length (up to 28 days),
/// `delete_seconds` how much of a banned member's last messages go (up to
/// 7 days), `role` the role given or taken, `channel` the voice channel a
/// member is moved to, and `reason` what the audit log says.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Moderate {
    pub server: String,
    pub person: String,
    pub action: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minutes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delete_seconds: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reason: String,
}

impl Moderate {
    /// What `discord.moderate` can do.
    pub const ACTIONS: [&str; 13] = [
        "timeout",
        "end_timeout",
        "kick",
        "ban",
        "unban",
        "add_role",
        "remove_role",
        "mute",
        "unmute",
        "deafen",
        "undeafen",
        "move",
        "disconnect",
    ];
    /// The longest timeout Discord gives, in minutes: 28 days.
    pub const MAX_MINUTES: u64 = 28 * 24 * 60;
    /// The most of a banned member's messages Discord deletes: 7 days.
    pub const MAX_DELETE_SECONDS: u32 = 7 * 24 * 60 * 60;
    /// The longest reason the audit log keeps.
    pub const REASON_CHARS: usize = 512;
}

/// `discord.invite` and `ui.open_invite`: an invite's code, or a link or
/// words holding one (`discord.gg/abc`, `https://discord.com/invite/abc`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InviteCode {
    pub code: String,
}

/// What `discord.invite` answers: the server an invite is to, the channel
/// joining lands in, and whether this account is in the server already.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InviteView {
    pub code: String,
    /// The server, by its id as `servers.list` names it, its name and the
    /// address of its icon.
    pub server: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// The channel joining lands in, by its room id and its name.
    pub room: String,
    pub channel: String,
    pub voice: bool,
    /// How many members the server has and how many are online, when
    /// Discord counts them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub members: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub online: Option<u64>,
    /// This account is in the server.
    pub member: bool,
}

/// `voice.join`: the voice channel or DM whose call to join, and whether the
/// camera goes on once it connects.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VoiceJoin {
    pub room: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub video: bool,
}

/// `ui.open_beside`: the room to show beside the open conversation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpenBeside {
    pub room: String,
}

/// `ui.open_role_settings`: one role in its server's settings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpenRoleSettings {
    pub server: String,
    pub role: String,
}

/// `people.get`: one person the application knows of.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeopleGet {
    pub person: String,
}

/// `people.member`: one person as one server sees them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeopleMember {
    pub server: String,
    pub person: String,
}

/// `people.member`'s answer: the person, with what the server adds about them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberView {
    #[serde(flatten)]
    pub person: crate::event::PersonView,
    /// The server whose member list this is, by its id; none for a DM's or
    /// a group's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
    /// The ids of their roles in that server, as far as Icebreak knows.
    #[serde(default)]
    pub roles: Vec<String>,
    /// `online`, `idle`, `dnd` or `offline`, when the network says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub presence: Option<String>,
    /// The RGB colour of their name there, from their highest coloured role.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<u32>,
    /// Their custom status, else what they're doing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activity: Option<String>,
    /// When their timeout there ends, in Unix milliseconds, while it lasts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timed_out_until: Option<u64>,
}

/// A command a person typed in the composer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandInvocation {
    pub name: String,
    /// The options, by name.
    #[serde(default)]
    pub options: serde_json::Map<String, Value>,
    /// The room the person typed it in, or the one on screen for a command
    /// run from a menu row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room: Option<String>,
}

/// What a command answered.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandOutcome {
    /// Nothing to show.
    None,
    /// A line for the person, shown in the room they typed it in.
    Notice {
        text: String,
    },
    /// The command's JSON answer, for a plugin that wants it.
    Value(Value),
    Failed {
        message: String,
    },
}
