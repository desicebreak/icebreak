use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatMember {
    pub id: String,
    /// A Discord application's account, which the list marks APP.
    pub bot: bool,
    /// The display name, or the user ID without one, as on the member's messages.
    pub name: String,
    /// Their Discord username, such as `ann`.
    pub username: Option<String>,
    pub role: Role,
    /// The address of their avatar; see [`DiscordCommand::Pictures`].
    pub avatar: Option<String>,
    /// The address of the decoration they wear around it, and their
    /// nameplate, which a member list draws behind their row.
    pub decoration: Option<Arc<str>>,
    pub nameplate: Option<Nameplate>,
    /// How they draw their name.
    pub style: Option<Arc<NameStyle>>,
    /// The heading Discord lists them under, with its size, such as
    /// `Online — 12`. Matrix members are grouped by `role` instead.
    pub group: Option<String>,
    /// The address of the picture of the role their group is, and of the
    /// highest of their roles that has one, which a member list draws by
    /// the group's heading and by their name.
    pub group_icon: Option<Arc<str>>,
    pub role_icon: Option<Arc<str>>,
    /// Whether they're around; Matrix members have no presence here.
    pub presence: Option<Presence>,
    /// The RGB colour of their name, from their highest coloured Discord role,
    /// and where its gradient ends when that role's name is one.
    pub color: Option<u32>,
    pub color_end: Option<(u32, Option<u32>)>,
    /// Their custom status, else what they're doing, from Discord, and
    /// what they're doing in full.
    pub activity: Option<String>,
    pub activities: Activities,
    /// Their Discord roles' ids, as far as they're known, shared with what
    /// learned them; empty for Matrix. See `Application::server_roles`.
    pub roles: Arc<[String]>,
    /// When their Discord timeout ends, in Unix milliseconds, while they're
    /// timed out as far as Icebreak knows.
    pub timed_out_until: Option<u64>,
    /// The server tag they wear by their name, on Discord.
    pub tag: Option<ServerTag>,
    /// Since when they've boosted the Discord server, in Unix milliseconds,
    /// while they do.
    pub boosting_since: Option<u64>,
}

/// Someone to start a DM with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Contact {
    /// Their Discord or Matrix user id.
    pub id: String,
    pub name: String,
    /// The address of their avatar; see [`DiscordCommand::Pictures`].
    pub avatar: Option<String>,
    /// Who they are to this account, such as "Discord friend", or their Matrix id.
    pub detail: String,
    pub discord: bool,
}

/// A role or group a message can mention, such as a Discord role or @everyone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MentionGroup {
    pub name: String,
    /// How a message says it on its network, such as `<@&20>` or `@everyone`.
    pub mention: String,
    /// The RGB colour of the role.
    pub color: Option<u32>,
    /// A channel, which `#` mentions, rather than a role or group.
    pub channel: bool,
    /// A voice channel, which the suggestions mark with a speaker.
    pub voice: bool,
}

/// Whether a Discord member is around, as their status dot shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Presence {
    Online,
    /// Online, and only on a phone.
    Mobile,
    Idle,
    DoNotDisturb,
    Offline,
}

/// The presence a Discord account can select.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AccountPresence {
    #[default]
    Online,
    Idle,
    DoNotDisturb,
    Invisible,
}

impl AccountPresence {
    pub fn from_wire(status: &str) -> Option<Self> {
        match status {
            "online" => Some(Self::Online),
            "idle" => Some(Self::Idle),
            "dnd" => Some(Self::DoNotDisturb),
            "invisible" => Some(Self::Invisible),
            _ => None,
        }
    }

    pub fn as_wire(self) -> &'static str {
        match self {
            Self::Online => "online",
            Self::Idle => "idle",
            Self::DoNotDisturb => "dnd",
            Self::Invisible => "invisible",
        }
    }

    pub fn indicator(self) -> Presence {
        match self {
            Self::Online => Presence::Online,
            Self::Idle => Presence::Idle,
            Self::DoNotDisturb => Presence::DoNotDisturb,
            Self::Invisible => Presence::Offline,
        }
    }
}

pub struct RoomIndex {
    pub rooms: Vec<ChatRoom>,
    pub servers: Vec<ChatServer>,
}

/// Where a message is in the SDK's persistent send queue.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Delivery {
    #[default]
    Sent,
    Sending,
    /// Percentage of attachment bytes supplied to the upload requests.
    Uploading(u8),
    /// A connection problem paused the queue; Icebreak sends it when the connection returns.
    Waiting,
    /// The server refused it; it stays until the user retries or cancels it.
    Failed,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reply {
    pub author: String,
    /// The address of the author's avatar, where the network gives one; see
    /// [`DiscordCommand::Pictures`].
    pub avatar: Option<String>,
    pub body: String,
    /// The original includes an image attachment, with or without a caption.
    pub has_image: bool,
    /// The Discord custom emoji in `body`, which show as pictures once their
    /// pictures arrive.
    pub emoji: Vec<CustomEmoji>,
    /// The original message's item, to jump to it; none when it's gone.
    pub item: Option<String>,
    /// The author's role colour, where the network gives one.
    pub color: Option<u32>,
    /// The author's server tag, which Discord's quote shows after the name.
    pub tag: Option<ServerTag>,
}

/// Who used which Discord app command a message answers, as the line
/// above it says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UsedCommand {
    /// Who used it, by name in the conversation, and Matrix-style user id,
    /// which opens their card.
    pub user: String,
    pub sender: String,
    /// The address of their avatar; see [`DiscordCommand::Pictures`].
    pub avatar: Option<String>,
    /// Their role colour, where the network gives one.
    pub color: Option<u32>,
    /// The command as the line names it: `/name sub` for a slash command,
    /// its name for one used from a person's or message's menu.
    pub name: String,
    /// A slash command, which clicking puts in the composer for its picker
    /// to find: its name without the `/` or its subcommands.
    pub slash: Option<String>,
    /// The person a command from their menu was used on, by name.
    pub target: Option<String>,
}
