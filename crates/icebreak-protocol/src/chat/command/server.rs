//! What the UI asks of servers: joining and leaving, invites, events,
//! channels and their overwrites, and every page of a server's settings.

use super::*;

/// What the UI asks of a server, its channels and its settings.
#[derive(Clone)]
pub enum ServerCommand {
    /// Fetch public servers for Server Discovery; [`ServerEvent::DiscoverLoaded`] follows.
    DiscoverServers {
        category: Option<u32>,
        query: String,
        offset: u32,
    },
    /// Read and shape an icon file chosen for a new server;
    /// [`ServerEvent::ServerCreateIconRead`] follows.
    ReadServerCreateIcon(std::path::PathBuf),
    /// Create a new Discord server (`POST /guilds`); [`ServerEvent::ServerCreated`] follows.
    CreateServer {
        name: String,
        icon: Option<PickedPicture>,
    },
    FolderNotifications {
        servers: Vec<String>,
        change: NotificationChange,
    },
    /// Move a Discord server's channels and categories, by the server's id,
    /// as dragging them in its channel list does, locking the permissions
    /// of the channel `lock` names, by room id, to its new category's.
    /// Snapshots show them moved at once, and as they were again if Discord
    /// refuses, which comes back as [`Event::Error`].
    MoveChannels {
        server: String,
        placements: Vec<ChannelPlacement>,
        lock: Option<String>,
    },
    /// Set a Discord server's own flags in this account's settings for it,
    /// by its server id, which turn Show All Channels on or off, with the
    /// flags of the channels it `follow`s by id; snapshots show it once
    /// Discord confirms it, and a failure comes back as [`Event::Error`].
    ShowAllChannels {
        server: String,
        flags: u64,
        follow: Vec<(String, u64)>,
    },
    /// Make an invite to a Discord server's channel, by its room id, that
    /// lasts `max_age` seconds, 0 for good, and works `max_uses` times, 0
    /// for any number; [`ServerEvent::InviteMade`] follows.
    CreateInvite {
        room: String,
        max_age: u32,
        max_uses: u32,
    },
    /// Invite a Discord user to a server: make an invite to its channel,
    /// by its room id, that works once and lasts a day, and send its link
    /// in a message to their DM, opening the DM if need be; or send `link`,
    /// an invite made already. [`ServerEvent::InviteSent`] follows.
    SendInvite {
        user: String,
        room: String,
        link: Option<String>,
    },
    /// Look up an invite to a Discord server by its code, before joining
    /// by it; `typed` is what someone typed into Join a Server, if they
    /// did. [`ServerEvent::InviteResolved`] follows.
    ResolveInvite {
        code: String,
        typed: Option<String>,
    },
    /// Join a Discord server by the invite `preview` shows, from Join a
    /// Server, or from a clicked invite link with `from_link`.
    /// [`ServerEvent::JoinCaptcha`] follows for each captcha Discord asks for
    /// first, and then [`ServerEvent::ServerJoined`].
    JoinServer {
        // Boxed: it's the largest command by far.
        preview: Box<InvitePreview>,
        from_link: bool,
    },
    /// Look up a Discord server's scheduled event by its server and
    /// event ids, with whether this account is interested in it.
    /// [`ServerEvent::EventResolved`] follows.
    ResolveEvent {
        guild: String,
        event: String,
    },
    /// Make a scheduled event in a server; [`ServerEvent::EventCreated`]
    /// follows.
    CreateEvent {
        server: String,
        event: Box<icebreak_model::chat::NewEvent>,
    },
    /// Mark this account interested in the scheduled event `preview`
    /// shows, or no longer interested in it.
    /// [`ServerEvent::EventInterestSet`] follows.
    SetEventInterest {
        preview: Box<EventPreview>,
        interested: bool,
    },
    /// Make a channel or category in a Discord server, by its server id,
    /// inside the category `parent` names by its room id, or a copy of
    /// `copy_of`'s channel, by its room id, with these settings;
    /// [`ServerEvent::ChannelSaved`] follows with the new one's room id.
    CreateChannel {
        server: String,
        kind: ChannelKind,
        parent: Option<String>,
        copy_of: Option<String>,
        /// What it lets whom do; a copy has its original's.
        overwrites: Vec<ChannelOverwrite>,
        settings: Box<ChannelSettings>,
    },
    /// A Discord channel's or category's settings, by its room id, for its
    /// dialog; [`ServerEvent::ChannelLoaded`] follows.
    ChannelSettings {
        room: String,
        voice: bool,
    },
    EditChannel {
        room: String,
        kind: ChannelKind,
        settings: Box<ChannelSettings>,
        change_region: bool,
    },
    DeleteChannel {
        room: String,
    },
    /// Change a Discord channel's or category's overwrites, by its room id;
    /// [`ServerEvent::OverwritesChanged`] follows.
    ChangeOverwrites {
        room: String,
        change: OverwriteChange,
    },
    /// The names of members a channel's overwrites are for, by their user
    /// ids; [`ServerEvent::OverwriteNames`] follows.
    OverwriteNames {
        room: String,
        members: Vec<String>,
    },
    /// Leave a Discord server, by its server id; [`ServerEvent::Left`] follows.
    LeaveServer {
        server: String,
    },
    /// Save a Discord server's privacy settings (DMs, message requests,
    /// activity status, activity joining); [`ServerEvent::ServerPrivacySaved`] follows.
    SetServerPrivacy {
        server: String,
        privacy: ServerPrivacy,
    },
    /// Delete a Discord server this account owns, confirming with
    /// two-factor authentication if Discord asks; [`ServerEvent::ServerDeleted`]
    /// follows.
    DeleteServer {
        server: String,
    },
    /// Give a Discord server this account owns to a member, by user id,
    /// with the code Discord emailed or none, confirming with two-factor
    /// authentication if Discord asks; [`ServerEvent::ServerTransferred`]
    /// follows.
    TransferServer {
        server: String,
        user: String,
        code: Option<String>,
    },
    /// Have Discord email the code that gives a server away;
    /// [`ServerEvent::ServerPincodeSent`] follows.
    SendServerPincode {
        server: String,
    },
    /// Places a server in a folder or moves a server or folder beside a tile.
    FileServer {
        server: String,
        source_folder: bool,
        target: String,
        folder: bool,
        before: Option<bool>,
    },
    /// Names and colours a folder of the rail, by the network's own id for
    /// it; none goes back to the network's name or colour.
    EditFolder {
        folder: String,
        name: Option<String>,
        color: Option<u32>,
    },
    /// A page of a Discord server's settings, by its server id, as it
    /// opens; [`ServerEvent::ServerSettingsLoaded`] follows.
    ServerSettings {
        server: String,
        section: SettingsSection,
    },
    /// Find games by name among those Discord knows, for Server Profile;
    /// [`ServerEvent::ServerGamesFound`] follows, unless more is typed.
    FindServerGames {
        server: String,
        query: String,
    },
    /// Read the picture at `path` for a server, as Discord takes it, with a
    /// preview; [`ServerEvent::ServerPicture`] follows.
    ServerPicture {
        kind: ServerPicture,
        path: PathBuf,
    },
    /// Save what changed on a page of a Discord server's settings;
    /// [`ServerEvent::ServerSettingsSaved`] follows.
    SaveServerSettings {
        server: String,
        change: Box<ServerSettingsChange>,
    },
    /// Do something on Roles in a Discord server's settings that Discord's
    /// client does at once, without the bar.
    RoleAction {
        server: String,
        action: RoleAction,
    },
    /// Do something on Bans in a Discord server's settings.
    Bans {
        server: String,
        action: BansAction,
    },
    /// A page of a Discord server's audit log; [`ServerEvent::AuditLogLoaded`]
    /// follows.
    AuditLog {
        server: String,
        query: AuditQuery,
    },
    /// A chunk of a Discord server's members, as Members searches them;
    /// [`ServerEvent::MembersFound`] follows, after [`ServerEvent::MembersIndexing`]
    /// while Discord indexes the server.
    Members {
        server: String,
        query: MembersQuery,
    },
    /// What Members does to several members at once;
    /// [`ServerEvent::MembersDone`] follows.
    MembersAction {
        server: String,
        action: MembersAction,
    },
    /// What Invites asks of Discord; [`ServerEvent::InvitesLoaded`],
    /// [`ServerEvent::InviteRevoked`] or [`ServerEvent::ServerPaused`] follows.
    Invites {
        server: String,
        action: InvitesAction,
    },
    /// What Emoji asks of Discord; [`ServerEvent::EmojisChanged`] follows.
    Emoji {
        server: String,
        action: EmojiAction,
    },
    /// A server's preview, for the card that an emoji of it opens: how many of
    /// its members are online, and whether Discover lists it.
    /// [`ServerEvent::ServerPreview`] follows.
    ServerPreview {
        server: String,
    },
    /// The profile of the server a server tag is from, for the tag's card.
    /// [`ServerEvent::TagServer`] follows.
    TagServer {
        server: String,
    },
    /// What Stickers asks of Discord; [`ServerEvent::StickersChanged`] follows.
    Stickers {
        server: String,
        /// Boxed: a new sticker's form and file would make every command
        /// bigger.
        action: Box<StickerAction>,
    },
    /// What Soundboard in Server Settings asks of Discord;
    /// [`ServerEvent::SoundboardChanged`] follows.
    SoundboardAdmin {
        server: String,
        action: Box<SoundAction>,
    },
    /// Read an MP3 or OGG file chosen for a new server soundboard sound;
    /// [`ServerEvent::ServerSoundFile`] follows.
    ServerSoundFile {
        path: PathBuf,
    },
    /// Ask Discord for Integrations: the server's webhooks when `webhooks`,
    /// its bots and apps when `integrations`;
    /// [`ServerEvent::ServerSettingsLoaded`] follows.
    ServerIntegrations {
        server: String,
        webhooks: bool,
        integrations: bool,
    },
    /// What Integrations or Server Template in Server Settings asks of
    /// Discord; [`ServerEvent::ServerSettingsExtraDone`] follows.
    ServerSettingsExtra {
        server: String,
        action: Box<ServerSettingsExtraAction>,
    },
    /// Load a Discord server's onboarding prompts and/or membership
    /// verification form; [`ServerEvent::OnboardingLoaded`] follows.
    LoadOnboarding {
        server: String,
        prompts: bool,
        verification: bool,
    },
    /// Submit onboarding answers and/or membership verification form for a
    /// Discord server; [`ServerEvent::OnboardingSubmitted`] follows.
    SubmitOnboarding {
        server: String,
        onboarding: Option<Box<OnboardingSubmission>>,
        verification: Option<Box<VerificationForm>>,
    },
}
