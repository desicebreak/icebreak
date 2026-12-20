use super::*;

/// A way to confirm with two-factor authentication, as Discord offers them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MfaMethod {
    /// A passkey or security key, which takes Discord's app.
    Passkey,
    /// A code from an authenticator app.
    App,
    /// A code Discord texts.
    Sms,
    Password,
    /// One of the account's backup codes.
    Backup,
}

/// A page of a Discord server's settings, as its sidebar lists them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsSection {
    Profile,
    Engagement,
    BoostPerks,
    Emoji,
    Stickers,
    Soundboard,
    Members,
    Roles,
    Invites,
    Integrations,
    Safety,
    AuditLog,
    Bans,
    Template,
}

/// A picture of a Discord server's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServerPicture {
    Icon,
    Banner,
    /// The invite background.
    Splash,
    /// The icon of the role open on Roles.
    RoleIcon,
    /// A new emoji's or sticker's.
    Emoji,
    Sticker,
}

/// What a page of a Discord server's settings shows, as Discord sent it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerSettingsPage {
    Profile(ServerProfile),
    /// Engagement's and Boost Perks', which the guild object holds.
    Guild(GuildSettings),
    Roles(ServerRoles),
    /// The first batch of the server's bans.
    Bans(Vec<Ban>),
    /// The audit log's newest page.
    AuditLog(AuditLog),
    /// The newest members, as Members first finds them, and how many there
    /// are in all.
    Members {
        members: Vec<ListedMember>,
        total: Option<u64>,
    },
    /// The server's invites, and its settings, which say whether invites
    /// are paused.
    Invites {
        invites: Vec<ServerInvite>,
        settings: GuildSettings,
    },
    /// The server's emoji or stickers, and its settings, which give its
    /// slots.
    Emoji {
        emojis: Vec<ServerEmoji>,
        settings: GuildSettings,
    },
    Stickers {
        stickers: Vec<ServerSticker>,
        settings: GuildSettings,
    },
    Soundboard {
        sounds: Vec<ServerSound>,
        settings: GuildSettings,
    },
    /// Each list is `None` when this account may not see it: webhooks take
    /// Manage Webhooks, bots and apps Manage Server, as Discord's client
    /// asks for them.
    Integrations {
        webhooks: Option<Vec<ServerWebhook>>,
        integrations: Option<Vec<ServerIntegration>>,
    },
    Template(Option<ServerTemplate>),
}

/// A webhook listed in Server Settings > Integrations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerWebhook {
    pub id: String,
    /// 1 incoming, 2 channel follower, 3 application.
    pub kind: u8,
    pub channel_id: Option<String>,
    pub name: String,
    pub token: Option<String>,
}

/// A connected bot or integration listed in Server Settings > Integrations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerIntegration {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub enabled: bool,
    pub account_name: Option<String>,
}

/// A server template listed in Server Settings > Server Template.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerTemplate {
    pub code: String,
    pub name: String,
    pub description: String,
    pub usage_count: u64,
    pub creator_name: String,
    pub is_dirty: bool,
}

/// What Integrations and Server Template change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerSettingsExtraAction {
    CreateWebhook { channel_id: String, name: String },
    DeleteWebhook { id: String },
    CreateTemplate { name: String, description: String },
    SyncTemplate { code: String },
    DeleteTemplate { code: String },
}

/// Result of a [`ServerSettingsExtraAction`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerSettingsExtraOutcome {
    WebhookCreated(ServerWebhook),
    WebhookDeleted(String),
    TemplateChanged(Option<ServerTemplate>),
}

/// A page of a Discord server's audit log, as Discord sends it: its
/// entries, newest first, and the names they refer to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AuditLog {
    pub entries: Vec<AuditEntry>,
    /// The users the entries name, by id.
    pub users: HashMap<String, AuditUser>,
    /// The names of the webhooks, integrations, threads, events, AutoMod
    /// rules and app commands the entries name, by id.
    pub names: HashMap<String, String>,
}

/// Something done in a Discord server, as its audit log records it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AuditEntry {
    /// A snowflake, which holds when.
    pub id: String,
    /// Discord's `action_type`, such as 20 for a kick.
    pub action: u16,
    pub target: Option<String>,
    /// Who did it, by user id.
    pub user: Option<String>,
    pub reason: Option<String>,
    pub changes: Vec<AuditChange>,
    /// What Discord adds for some actions, such as a count or a channel.
    pub options: serde_json::Value,
}

/// A field an entry changed, from and to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AuditChange {
    pub key: String,
    pub old: serde_json::Value,
    pub new: serde_json::Value,
}

/// A user an audit log names: their username, as Discord's log shows it,
/// and their avatar's address.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AuditUser {
    pub name: String,
    pub avatar: String,
}

/// Which audit log entries to fetch: before an entry's id, by a user, of
/// an action.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AuditQuery {
    pub before: Option<String>,
    pub user: Option<String>,
    pub action: Option<u16>,
}

/// Someone banned from a Discord server, as Bans lists them: their name,
/// and their username under it once they have a display name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ban {
    pub user: RoleMember,
    /// Why, as the moderator gave it; none from a ban made while Bans was
    /// open, as in Discord's client.
    pub reason: Option<String>,
}

/// What Roles shows: a server's roles and what they may have.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerRoles {
    /// Highest first, @everyone last.
    pub roles: Vec<RoleDetail>,
    /// The server's boost level or features give roles icons
    /// (`ROLE_ICONS`).
    pub role_icons: bool,
    /// A Community server, whose roles have Stage and Insights permissions.
    pub community: bool,
    /// A role to open, which the action that sent these just made.
    pub open: Option<String>,
}

/// A role of a Discord server in full, as Roles shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RoleDetail {
    pub id: String,
    pub name: String,
    pub permissions: u64,
    /// Higher roles list first; @everyone is 0.
    pub position: i64,
    /// Its colour, 0 for none, and a gradient's others, which Icebreak
    /// keeps as they are.
    pub color: u32,
    pub secondary_color: Option<u32>,
    pub tertiary_color: Option<u32>,
    /// Listed apart from online members.
    pub hoist: bool,
    pub mentionable: bool,
    /// What gives it, when not people.
    pub managed: Option<RoleManager>,
    /// Its icon's address, or a Unicode emoji in its place.
    pub icon: Option<String>,
    pub unicode_emoji: Option<String>,
    /// How many members hold it.
    pub members: u64,
}

/// What gives a role, when people don't.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoleManager {
    Bot,
    Booster,
    Integration,
}

/// A role as saving it sends it: every field, as Discord's client sends
/// them, and its icon only when it changes.
#[derive(Clone, Debug)]
pub struct RoleChange {
    pub id: String,
    pub name: String,
    pub permissions: u64,
    pub color: u32,
    pub secondary_color: Option<u32>,
    pub tertiary_color: Option<u32>,
    pub hoist: bool,
    pub mentionable: bool,
    /// A new icon, or `None` to remove it, which removes the emoji too.
    pub icon: Option<Option<PickedPicture>>,
    pub unicode_emoji: Option<String>,
}

/// A Discord channel's or category's change to what a role or member may
/// do there: the bits it allows and those it denies, over the server's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChannelOverwrite {
    /// The role's id, the server's for @everyone, or the member's user id.
    pub id: String,
    pub member: bool,
    pub allow: u64,
    pub deny: u64,
}

/// What Channel Permissions has Discord do with a channel's overwrites.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OverwriteChange {
    /// Set these, one at a time: a save, or a role or member added.
    Put(Vec<ChannelOverwrite>),
    /// Take a role's or member's off.
    Delete(String),
    /// Replace them all with these, the category's, as Sync Now does.
    Sync(Vec<ChannelOverwrite>),
}

/// A member as Members lists them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedMember {
    /// Their name here, username and avatar.
    pub person: RoleMember,
    pub roles: Vec<String>,
    /// When they joined the server, in Unix milliseconds.
    pub joined: u64,
    /// Until when they're timed out, in Unix milliseconds; 0 for not.
    pub timed_out_until: u64,
    /// Discord's safety signals: unusual DMs lately, an account it
    /// suspects of spam, a name AutoMod quarantined.
    pub unusual_dms: bool,
    pub spammer: bool,
    pub quarantined: bool,
    pub joined_by: JoinMethod,
    /// A bot, which can't be given the server.
    pub bot: bool,
}

/// How a member joined a server, as Members' Join Method shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum JoinMethod {
    #[default]
    Unknown,
    Bot,
    /// An integration, such as `twitch` or `youtube`.
    Integration(Option<String>),
    Discovery,
    Hub,
    /// An invite's code.
    Invite(String),
    Vanity(String),
    /// Manual verification, with the invite's code if any.
    Manual(Option<String>),
    LinkedChannel,
}

/// A server's custom emoji, as Emoji lists it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerEmoji {
    pub id: String,
    pub name: String,
    pub animated: bool,
    /// Usable: a server that lost boosts keeps emoji past its slots,
    /// unavailable.
    pub available: bool,
    /// Who uploaded it, when Discord says.
    pub user: Option<RoleMember>,
    /// Its picture's address, the one the emoji picker shows.
    pub picture: String,
}

/// A server's sticker, as Stickers lists it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerSticker {
    pub id: String,
    pub form: StickerForm,
    /// Discord's `format_type`: 1 PNG, 2 APNG, 3 Lottie, 4 GIF.
    pub format: u8,
    pub available: bool,
    /// Who uploaded it, by id, and as a user when Discord says.
    pub user_id: Option<String>,
    pub user: Option<RoleMember>,
    /// Its picture's address; none for Lottie, which isn't drawn.
    pub picture: Option<String>,
}

/// A server's soundboard sound, as Soundboard in Server Settings lists it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerSound {
    pub id: String,
    pub form: SoundForm,
    pub emoji_id: Option<String>,
    /// Its custom emoji's picture, when it has one.
    pub emoji_picture: Option<String>,
    pub available: bool,
    pub user_id: Option<String>,
    pub user: Option<RoleMember>,
}

/// An invite to a Discord server, as Invites lists it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerInvite {
    pub code: String,
    pub inviter: Option<RoleMember>,
    /// The channel it leads to, as `#name`.
    pub channel: String,
    pub uses: u64,
    /// Its limit, 0 for none.
    pub max_uses: u64,
    /// When it expires, in Unix seconds; none for never.
    pub expires: Option<u64>,
    /// The roles it gives, by id.
    pub roles: Vec<String>,
    /// New members skip join applications.
    pub bypass: bool,
}

/// A member holding a role, as Manage Members lists them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RoleMember {
    pub id: String,
    pub name: String,
    pub username: Option<String>,
    pub avatar: String,
}

/// A Discord server's settings, as its Engagement and Boost Perks pages
/// show them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GuildSettings {
    /// The channel system messages go to, by its Discord id.
    pub system_channel: Option<String>,
    /// Which system messages Discord leaves out, each bit suppressing one:
    /// Discord's `system_channel_flags`.
    pub system_flags: u64,
    /// Whether members who set nothing are notified of every message, 0,
    /// or only of mentions, 1.
    pub default_notifications: u8,
    /// The voice channel idle members move to, by its Discord id, and
    /// after how many seconds.
    pub afk_channel: Option<String>,
    pub afk_timeout: u32,
    /// The addresses of its banner and invite background, when set.
    pub banner: Option<String>,
    pub splash: Option<String>,
    pub progress_bar: bool,
    /// Its boost level, 0 to 3, and Discord's features, which the level
    /// unlocks, such as `BANNER`.
    pub premium_tier: u8,
    pub features: Vec<String>,
    /// Safety Setup's: what members must have done before they may talk,
    /// 0 nothing to 4 a verified phone; whose images Discord filters, 0 no
    /// one, 1 those without roles, 2 everyone's; and whether moderators
    /// need two-factor authentication, 1, or not, 0.
    pub verification_level: u8,
    pub explicit_content_filter: u8,
    pub mfa_level: u8,
    /// When paused invites and DMs resume, in Unix seconds.
    pub invites_paused_until: Option<u64>,
    pub dms_paused_until: Option<u64>,
    /// The emoji slots its boosts add to each kind's 50, when Discord says.
    pub extra_emoji_slots: Option<u16>,
}

impl GuildSettings {
    /// Whether Discord gives the server a feature.
    pub fn has(&self, feature: &str) -> bool {
        self.features.iter().any(|known| known == feature)
    }
}

/// A Discord server's profile, as Server Profile shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerProfile {
    pub name: String,
    pub description: String,
    /// The address of its icon, when it has one; see
    /// [`DiscordCommand::Pictures`].
    pub icon: Option<String>,
}

/// What saving a page of a Discord server's settings changes: each field
/// that does.
#[derive(Clone, Debug)]
pub enum ServerSettingsChange {
    Profile {
        name: Option<String>,
        description: Option<String>,
        /// A new icon, or `None` to remove it.
        icon: Option<Option<PickedPicture>>,
    },
    /// Engagement's and Boost Perks', saved with `PATCH /guilds/{id}`.
    Guild {
        /// A channel by its Discord id, or `None` for none.
        system_channel: Option<Option<String>>,
        system_flags: Option<u64>,
        default_notifications: Option<u8>,
        afk_channel: Option<Option<String>>,
        afk_timeout: Option<u32>,
        banner: Option<Option<PickedPicture>>,
        splash: Option<Option<PickedPicture>>,
        progress_bar: Option<bool>,
        verification_level: Option<u8>,
        explicit_content_filter: Option<u8>,
    },
    /// Whether moderators need two-factor authentication, 1, or not, 0,
    /// saved with `POST /guilds/{id}/mfa`.
    MfaLevel(u8),
    /// Roles': the roles that move, as `(id, position)`, then the open
    /// role, if it changed.
    Roles {
        positions: Vec<(String, i64)>,
        role: Option<Box<RoleChange>>,
    },
}
