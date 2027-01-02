//! What a network says of a server: its settings, channels, roles, bans,
//! invites, emoji, stickers, sounds, onboarding and events.

use super::*;

/// What a network says of a server, in answer to a [`ServerCommand`] or as
/// it changes.
pub enum ServerEvent {
    /// Whether the account's server folders were saved.
    ServerFiled(Result<(), String>),
    /// One page of discoverable servers from [`ServerCommand::DiscoverServers`].
    DiscoverLoaded {
        category: Option<u32>,
        query: String,
        offset: u32,
        result: Result<DiscoveryPage, String>,
    },
    /// The icon read by [`ServerCommand::ReadServerCreateIcon`].
    ServerCreateIconRead(Result<PickedPicture, String>),
    /// The server id created by [`ServerCommand::CreateServer`], or an error.
    ServerCreated(Result<String, String>),
    /// A Discord channel's settings [`ServerCommand::ChannelSettings`]
    /// asked for, by its room id, or why they didn't come.
    ChannelLoaded {
        room: String,
        result: Result<ChannelSettings, String>,
    },
    /// Whether Discord made, changed or deleted the channel a dialog asked
    /// it to: the room id of one it made, or why it didn't.
    ChannelSaved(Result<Option<String>, String>),
    /// Whether Discord took a [`ServerCommand::ChangeOverwrites`], or why
    /// not.
    OverwritesChanged {
        room: String,
        result: Result<(), String>,
    },
    /// The members [`ServerCommand::OverwriteNames`] asked about, named.
    OverwriteNames {
        room: String,
        members: Vec<RoleMember>,
    },
    /// A page of a Discord server's settings, by its server id, as
    /// [`ServerCommand::ServerSettings`] asked, or why Discord didn't give
    /// it.
    ServerSettingsLoaded {
        server: String,
        section: SettingsSection,
        result: Result<ServerSettingsPage, String>,
    },
    /// The games a server's members play most, by application id, or why
    /// Discord didn't say, after its profile loaded; and what those and the
    /// profile's own are called.
    ServerGames {
        server: String,
        top: Result<Vec<String>, String>,
        games: Vec<ServerGame>,
    },
    /// The games [`ServerCommand::FindServerGames`] found so far, each list the
    /// last one with more at its end, and whether that's all but for covers.
    ServerGamesFound {
        server: String,
        query: String,
        result: Result<Vec<ServerGame>, String>,
        whole: bool,
    },
    /// The picture [`ServerCommand::ServerPicture`] read, from `path`, or
    /// why it can't be one.
    ServerPicture {
        kind: ServerPicture,
        path: PathBuf,
        result: Result<PickedPicture, String>,
    },
    /// A Discord server's settings changed, by its server id, as
    /// GUILD_UPDATE gives them, for its open settings to follow.
    ServerSettingsChanged {
        server: String,
        settings: Box<GuildSettings>,
    },
    /// The page Discord took the change to a server's settings on, as it
    /// now stands, or why Discord didn't take it.
    ServerSettingsSaved {
        server: String,
        result: Result<ServerSettingsPage, String>,
    },
    /// Outcome of [`ServerCommand::ServerSettingsExtra`].
    ServerSettingsExtraDone {
        server: String,
        result: Result<ServerSettingsExtraOutcome, String>,
    },
    /// A role was made or changed elsewhere, or by this account, as
    /// GUILD_ROLE_CREATE and GUILD_ROLE_UPDATE give it, for an open Roles
    /// to follow; its member count isn't known.
    ServerRoleChanged {
        server: String,
        role: Box<RoleDetail>,
    },
    ServerRoleDeleted {
        server: String,
        role: String,
    },
    /// Bans Discord sent for [`BansAction::More`] or [`BansAction::Search`],
    /// or why not.
    BansLoaded {
        server: String,
        searched: bool,
        result: Result<Vec<Ban>, String>,
    },
    /// The audit log page [`ServerCommand::AuditLog`] asked for, or why
    /// Discord didn't send it.
    AuditLogLoaded {
        server: String,
        query: AuditQuery,
        result: Result<AuditLog, String>,
    },
    /// The members [`ServerCommand::Members`] asked for, and how many
    /// match in all, or why Discord didn't send them.
    MembersFound {
        server: String,
        query: MembersQuery,
        result: Result<(Vec<ListedMember>, Option<u64>), String>,
    },
    /// Discord is indexing the server before it can search its members.
    MembersIndexing {
        server: String,
        query: MembersQuery,
    },
    /// What a [`ServerCommand::MembersAction`] came to, or why not.
    MembersDone {
        server: String,
        action: MembersAction,
        result: Result<MembersOutcome, String>,
    },
    /// A server's invites again, or why not.
    InvitesLoaded {
        server: String,
        result: Result<Vec<ServerInvite>, String>,
    },
    /// Whether Discord revoked an invite.
    InviteRevoked {
        server: String,
        code: String,
        result: Result<(), String>,
    },
    /// When a server's paused invites and DMs now resume, or why Discord
    /// didn't pause or resume them.
    ServerPaused {
        server: String,
        result: Result<(Option<u64>, Option<u64>), String>,
    },
    /// How many of a server's members are online, and whether Discover lists
    /// it, as [`ServerCommand::ServerPreview`] asked for the card of one of
    /// its emoji; or why Discord didn't answer.
    ServerPreview {
        server: String,
        result: Result<ServerPreview, String>,
    },
    /// What a server tag's card shows of the server it's from, as
    /// [`ServerCommand::TagServer`] asked.
    TagServer {
        server: String,
        result: TagServerAnswer,
    },
    /// Whether what Emoji asked of Discord went, uploading or not, and the
    /// server's emoji after it, when Discord sent them.
    EmojisChanged {
        server: String,
        upload: bool,
        result: Result<(), String>,
        emojis: Option<Vec<ServerEmoji>>,
    },
    /// The same for Stickers: `form` for an upload or an edit.
    StickersChanged {
        server: String,
        form: bool,
        result: Result<(), String>,
        stickers: Option<Vec<ServerSticker>>,
    },
    /// A server's stickers changed, as GUILD_STICKERS_UPDATE gives them,
    /// for an open Stickers.
    ServerStickers {
        server: String,
        stickers: Vec<ServerSticker>,
    },
    /// What Soundboard in Server Settings asked of Discord, and the server's
    /// sounds after it.
    SoundboardChanged {
        server: String,
        form: bool,
        result: Result<(), String>,
        sounds: Option<Vec<ServerSound>>,
    },
    /// The audio file [`ServerCommand::ServerSoundFile`] read, or why it was
    /// refused.
    ServerSoundFile {
        path: PathBuf,
        result: Result<PickedSound, String>,
    },
    /// Whether Discord lifted a user's ban, or why not.
    Unbanned {
        server: String,
        user: String,
        result: Result<(), String>,
    },
    /// What the audit log says of a user's ban, if it still has it.
    BanTraced {
        server: String,
        user: String,
        found: Option<BanRecord>,
    },
    /// Someone was banned elsewhere, or unbanned, as GUILD_BAN_ADD and
    /// GUILD_BAN_REMOVE say, for an open Bans to follow.
    ServerBan {
        server: String,
        ban: Box<Ban>,
        banned: bool,
    },
    /// The members [`RoleAction::Members`] found holding a role, or why
    /// not.
    RoleHolders {
        server: String,
        role: String,
        result: Result<Vec<RoleMember>, String>,
    },
    /// How many members hold a role after a membership change.
    RoleCount {
        server: String,
        role: String,
        count: u64,
    },
    /// The members [`RoleAction::FindMembers`] found for a text.
    RoleCandidates {
        server: String,
        query: String,
        members: Vec<RoleMember>,
    },
    /// Whether this account left a Discord server or group DM, by its
    /// server or room id, or why not.
    Left {
        place: String,
        result: Result<(), String>,
    },
    /// Whether a Discord server's privacy settings were saved, or why not.
    ServerPrivacySaved {
        server: String,
        result: Result<(), String>,
    },
    /// Whether Discord deleted a server, or why not.
    ServerDeleted {
        server: String,
        result: Result<(), String>,
    },
    /// Whether Discord gave a server away, or why not.
    ServerTransferred {
        server: String,
        result: Result<(), String>,
    },
    /// Whether Discord emailed the code to give a server away, or why not.
    ServerPincodeSent {
        server: String,
        result: Result<(), String>,
    },
    /// The code of the invite [`ServerCommand::CreateInvite`] made to a
    /// channel, by its room id, or why Discord made none.
    InviteMade {
        room: String,
        result: Result<String, String>,
    },
    /// Whether [`ServerCommand::SendInvite`] sent a Discord user an
    /// invite to the channel by its room id, or why not.
    InviteSent {
        user: String,
        room: String,
        result: Result<(), String>,
    },
    /// What the invite [`ServerCommand::ResolveInvite`] looked up by its
    /// code shows, or why Discord showed nothing.
    InviteResolved {
        code: String,
        result: Result<InvitePreview, String>,
    },
    /// The address of the page with a captcha Discord asked for before
    /// joining by the invite with this code.
    JoinCaptcha {
        code: String,
        page: String,
    },
    /// The server [`ServerCommand::JoinServer`] joined by the invite with
    /// this code, or why it didn't.
    ServerJoined {
        code: String,
        result: Result<JoinedServer, String>,
    },
    /// What [`ServerCommand::LoadOnboarding`] fetched for `server`.
    OnboardingLoaded {
        server: String,
        result: Result<OnboardingData, String>,
    },
    /// Whether [`ServerCommand::SubmitOnboarding`] succeeded for `server`.
    OnboardingSubmitted {
        server: String,
        result: Result<(), String>,
    },
    /// What the scheduled event [`ServerCommand::ResolveEvent`] looked
    /// up by its id shows, or why Discord showed nothing.
    EventResolved {
        event: String,
        result: Result<EventPreview, String>,
    },
    /// How much this account uses each channel, by the network's channel id,
    /// which comes once each time it connects.
    ChannelScores(std::collections::HashMap<String, f32>),
    /// Whether [`ServerCommand::CreateEvent`] made its event, or why not.
    EventCreated {
        server: String,
        result: Result<(), String>,
    },
    /// Whether [`ServerCommand::SetEventInterest`] marked this account
    /// `interested` in the event with this id, or why it didn't.
    EventInterestSet {
        event: String,
        interested: bool,
        result: Result<(), String>,
    },
}
