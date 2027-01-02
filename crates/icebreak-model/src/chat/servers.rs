use enumset::{EnumSet, EnumSetType};

use super::*;

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct VoicePerson {
    pub id: String,
    pub name: String,
    /// The address of their avatar; see [`MediaCommand::Pictures`].
    pub avatar: Option<String>,
    /// Muted or deafened, by themselves or by a Discord server.
    pub muted: bool,
    pub deafened: bool,
    /// Muted or deafened by the Discord server, which shows in red.
    pub server_muted: bool,
    /// Discord won't let them speak here (`suppress`): no Speak
    /// permission, the AFK channel, a stage's audience.
    pub speaking_blocked: bool,
    pub server_deafened: bool,
    /// Sharing their screen.
    pub streaming: bool,
    /// Their camera is on.
    pub video: bool,
    /// This account, in the call on another client, as Discord shows it:
    /// dimmed, without its icons.
    pub elsewhere: bool,
    /// When Icebreak saw them join the call, in Unix seconds; none for those
    /// already in it when it started.
    pub joined: Option<u64>,
    /// How they draw their name in the call's server, or everywhere, and
    /// the server tag they wear by it, on Discord.
    pub style: Option<Arc<NameStyle>>,
    pub tag: Option<ServerTag>,
}

#[derive(Clone, Default, PartialEq, Eq, Hash)]
pub struct ChatServer {
    pub id: String,
    pub name: String,
    pub channels: Vec<String>,
    /// A Discord server, reached through the linked Discord account.
    pub discord: bool,
    /// Its unread messages don't mark it in the rail; mentions still do.
    pub muted: bool,
    /// Out of reach in a Discord outage, shown as last known until it's back.
    pub unavailable: bool,
    /// The address of the server's icon; see [`MediaCommand::Pictures`].
    pub icon: Option<String>,
    /// The tag its members can wear, if it offers one.
    pub tag: Option<ServerTag>,
    /// The folder it sits in on the rail. A folder's servers come one after
    /// another in [`RoomIndex::servers`].
    pub folder: Option<ServerFolder>,
    /// Its muted channels stay out of the channel list, as this account's
    /// Discord notification settings for it say.
    pub hide_muted: bool,
    /// A Discord Community server, whose channel list opens Browse
    /// Channels.
    pub community: bool,
    /// Server onboarding is enabled with prompts (`GUILD_ONBOARDING_HAS_PROMPTS`).
    pub onboarding: bool,
    /// This account has not yet completed the server's onboarding prompts.
    pub onboarding_needed: bool,
    /// This account is still pending membership verification (rules gate).
    pub pending_verification: bool,
    /// The room id of its inactive (AFK) voice channel, which the rail
    /// leaves out of who is in voice, as Discord's server list does.
    pub afk_channel: Option<String>,
    /// The room ids of the channels this account pinned to the top of its
    /// channel list, a Discord server's, in the order they show there.
    pub pinned: Vec<String>,
    /// How many posts are new in each of its forums that has any, by the
    /// forum's room id: made since it was last read, and neither followed nor
    /// opened by this account.
    pub new_posts: Vec<(String, u64)>,
    /// The address of its banner, which tops its channel list.
    pub banner: Option<String>,
    /// Verified or partnered, which its name carries a tick for.
    pub verified: bool,
    /// When its paused invites resume, in Unix seconds ([`u64::MAX`] for
    /// no end), for an account that may Manage Server, which its rail
    /// tooltip tells while they're paused, as Discord's does. None for
    /// anyone else, or invites that aren't paused.
    pub invites_paused_until: Option<u64>,
    /// Its scheduled events that haven't ended, soonest first, which its
    /// channel list counts in an "N Events" row.
    pub events: Vec<ServerEvent>,
    /// How many boosts it has, when its owner shows the boost progress bar
    /// above its channels.
    pub boosts: Option<u32>,
    /// Its boost level, 1 to 3, which its header shows as a badge; none
    /// below level 1.
    pub premium_tier: Option<u8>,
    /// How many boosts it has, whether or not its progress bar shows,
    /// which the Server Boosts row's dialog counts.
    pub boost_count: u32,
    /// What this account may do in it as a whole, as its roles say; none
    /// for a Matrix space. See [`ChatRoom::allowed`].
    pub allowed: Permissions,
    /// What Icebreak can do in it, within its network's
    /// [`NetworkInfo::servers`](crate::network::NetworkInfo::servers).
    pub capabilities: crate::capability::ServerCapabilities,
    /// What this account may do in each of its categories, by the
    /// category's room id, which its channels' [`ChatRoom::category_id`]
    /// share; empty where it has none.
    pub category_allowed: Vec<(Arc<str>, Permissions)>,
}

/// A Discord server's scheduled event, as its events list shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ServerEvent {
    pub id: String,
    pub name: String,
    /// When it starts, in seconds since the epoch.
    pub start: i64,
    /// Where it is, if it says.
    pub location: Option<String>,
    /// Under way now.
    pub active: bool,
    pub interested: u64,
}

/// Where a new scheduled event happens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EventPlace {
    /// A voice channel, or a stage, by its room id.
    Channel { room: String, stage: bool },
    /// Somewhere outside the network, in the words of whoever makes it.
    Elsewhere(String),
}

/// A scheduled event to make. One elsewhere needs an end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewEvent {
    pub name: String,
    pub description: String,
    pub place: EventPlace,
    /// When it starts and ends, in Unix milliseconds.
    pub start_ms: u64,
    pub end_ms: Option<u64>,
}

/// Where a Discord channel or category goes in its server's channel list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChannelPlacement {
    pub room: String,
    /// Its position among those it lists with.
    pub position: i64,
    /// For a channel moving to another category, that category's room id,
    /// none for none.
    pub parent: Option<Option<String>>,
}

/// A Discord server's role, as a roles menu lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerRole {
    pub id: String,
    pub name: String,
    /// Higher roles list first, and outrank lower ones.
    pub position: i64,
    /// Its RGB colour, if it has one.
    pub color: Option<u32>,
    /// An integration such as a bot or boosting gives it; nobody grants or
    /// takes it by hand.
    pub managed: bool,
}

/// What a Discord server's roles may let this account do, as Discord names
/// it: `Application::may` asks. A room's or server's [`Permissions`] hold
/// those this account has there.
#[derive(Debug, Hash, EnumSetType)]
#[enumset(repr = "u64")]
pub enum Permission {
    CreateInvite,
    Kick,
    Ban,
    /// Time members out.
    Moderate,
    ManageRoles,
    ManageChannels,
    ManageServer,
    /// Change its own nickname.
    ChangeNickname,
    ManageNicknames,
    ViewChannel,
    SendMessages,
    /// Read a channel's earlier messages, which its list of threads needs
    /// for the archived ones and its search, and starting a public thread.
    ReadHistory,
    CreatePublicThreads,
    CreatePrivateThreads,
    /// Remove others' reactions, among more.
    ManageMessages,
    /// Post polls, besides sending messages.
    SendPolls,
    /// Send voice messages, besides sending messages.
    SendVoiceMessages,
    /// Manage threads and forum posts, and give posts a forum's moderated
    /// tags.
    ManageThreads,
    /// Join a voice channel.
    Connect,
    /// Any permission that opens the server's settings: Manage Server,
    /// Manage Roles, Ban Members and more, as Discord's client has them.
    Settings,
    /// Mute, deafen, and move or disconnect members in voice channels.
    MuteMembers,
    DeafenMembers,
    MoveMembers,
    ViewAuditLog,
    /// Change and delete any of a server's emoji and stickers, and add
    /// them and change one's own.
    ManageExpressions,
    CreateExpressions,
    /// Using another server's emoji here, in a message or a reaction.
    UseExternalEmojis,
    /// Sending another server's stickers here.
    UseExternalStickers,
    /// Links sent here show their previews.
    EmbedLinks,
    /// Files may go with a message here.
    AttachFiles,
    /// Create scheduled events, as Discord's client asks before showing its
    /// Events row: managing them all isn't enough on its own.
    CreateEvents,
    /// Administrator, which Discord's client asks before showing its
    /// Server Boosts row.
    Administrator,
    /// Managing a server's webhooks, which opens Integrations in Server Settings.
    ManageWebhooks,
}

/// What this account may do in a room or a server, as its network works it
/// out when it lists it: one bit per [`Permission`].
pub type Permissions = EnumSet<Permission>;

/// Which messages notify, in a Discord server or channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotifyLevel {
    All,
    Mentions,
    Nothing,
}

/// How a Discord server, channel or category notifies this account.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Notifications {
    /// Muted itself, at least till `muted_until`. A channel in a muted
    /// category shows muted too ([`ChatRoom::muted`]), but isn't itself.
    pub muted: bool,
    /// When the mute ends, in Unix milliseconds; none while it lasts until
    /// unmuted.
    pub muted_until: Option<u64>,
    /// Its own level; none to follow its category, or for a server, the
    /// server's default.
    pub level: Option<NotifyLevel>,
    /// The level that applies when `level` is none, as a menu's subtitle
    /// shows it.
    pub inherited: NotifyLevel,
}

/// A server's category as the channel list heads its channels with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedCategory {
    /// Its room id, which its menu takes.
    pub id: String,
    pub name: String,
    /// No channel sits in it, so it shows as its heading alone.
    pub empty: bool,
}

/// Effective privacy settings for one Discord server (true = allowed).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServerPrivacy {
    pub direct_messages: bool,
    pub message_requests: bool,
    pub activity_status: bool,
    pub activity_joining: bool,
}

impl Default for ServerPrivacy {
    fn default() -> Self {
        Self {
            direct_messages: true,
            message_requests: true,
            activity_status: true,
            activity_joining: true,
        }
    }
}

/// How a Discord server notifies this account, and its switches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServerNotifications {
    pub own: Notifications,
    /// @everyone and @here don't call on this account.
    pub suppress_everyone: bool,
    /// Role mentions don't call on this account.
    pub suppress_roles: bool,
    /// See [`ChatServer::hide_muted`].
    pub hide_muted: bool,
    /// Its channel list shows every channel, not only those this account
    /// follows; none where it can't choose, outside a Community server.
    pub show_all: Option<bool>,
}

/// How long a Discord DM, server, channel or category stays muted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Muting {
    Off,
    Minutes(u32),
    /// Until it's unmuted.
    Always,
}

/// A change to a Discord server's, channel's or category's notification
/// settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotificationChange {
    Mute(Muting),
    /// Which messages notify; none to follow the category's or the server's.
    Level(Option<NotifyLevel>),
    /// The rest are a server's alone.
    HideMuted(bool),
    SuppressEveryone(bool),
    SuppressRoles(bool),
}

/// A change to a Discord thread's shared metadata.
#[derive(Clone, Debug)]
pub enum ThreadEdit {
    Name(String),
    Tags(Vec<String>),
    Archived(bool),
}

/// What a Discord channel is. A channel that exists reads as text, voice or
/// a category; the rest are what a new one can be besides.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChannelKind {
    #[default]
    Text,
    Voice,
    Category,
    Announcement,
    Forum,
    Stage,
}

impl ChannelKind {
    /// It's read rather than talked in, and its name is lower case with
    /// dashes for spaces.
    pub fn is_text(self) -> bool {
        matches!(self, Self::Text | Self::Announcement | Self::Forum)
    }

    pub fn is_voice(self) -> bool {
        matches!(self, Self::Voice | Self::Stage)
    }

    /// Only a Community server has it.
    pub fn needs_community(self) -> bool {
        matches!(self, Self::Announcement | Self::Stage)
    }
}

/// A voice datacenter Discord offers for manual selection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoiceRegion {
    pub id: String,
    pub name: String,
}

/// What a Discord channel's dialog sets: its name, and for a text channel
/// its topic, how many seconds its slowmode makes each person wait between
/// messages, and whether it's age-restricted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChannelSettings {
    pub name: String,
    /// A new channel or category only those let in can see.
    pub private: bool,
    pub topic: String,
    pub slowmode: u32,
    pub nsfw: bool,
    pub rtc_region: Option<String>,
    pub voice_regions: Arc<[VoiceRegion]>,
    pub voice_regions_unavailable: bool,
}

/// A folder of servers on the rail, as Discord's server list keeps them.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ServerFolder {
    /// Unique across networks, such as `discord-folder:7`.
    pub id: String,
    /// Its name; none when it has none, and the rail names it by its servers.
    pub name: Option<String>,
    /// Its colour as RGB; none for the default.
    pub color: Option<u32>,
}

/// A room's standing from its power levels: Matrix's admin is 100 and moderator 50.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    Admin,
    Moderator,
    Member,
}

/// A channel saved to the account's Favorites, or a category there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChannelFavorite {
    pub id: String,
    pub name: String,
    pub reference: bool,
    pub category: bool,
    pub parent: String,
    pub position: u32,
    pub collapsed: bool,
}
