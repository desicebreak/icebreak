use super::*;

/// Commands only the linked Discord account carries out.
#[derive(Clone)]
pub enum DiscordCommand {
    /// Says which rows of the open channel's member list are in view,
    /// `first` to `last` of its [`MemberRows`], so Discord sends those and
    /// the rows near them.
    MemberRows {
        room: String,
        first: usize,
        last: usize,
    },
    /// A command a plugin's call made: carried out as any other, its HTTP
    /// requests made for the plugin, so how they meet Discord's rate limits
    /// comes back as [`Event::PluginRate`].
    #[cfg(feature = "plugins")]
    ForPlugin {
        plugin: String,
        command: Box<Command>,
    },
    /// The activities [`Event::PluginPresence`] asked about, as the plugins
    /// left them, or `None` for them as they were.
    #[cfg(feature = "plugins")]
    PluginPresence {
        id: u64,
        activities: Option<serde_json::Value>,
    },
    /// Something a plugin asked that Discord or Spotify answers; see
    /// [`PluginAsk`].
    #[cfg(feature = "plugins")]
    PluginAsk {
        plugin: String,
        call: u64,
        ask: Box<PluginAsk>,
    },
    /// Fetches the Activity panel's feed; [`Event::ActivityFeed`] follows,
    /// and [`Event::ActivityFeedDue`] when it's time to ask again.
    ActivityFeed,
    /// Who of these people a channel's Activity panel may show;
    /// [`Event::ActivityPeople`] follows.
    ActivityPeople {
        room: String,
        users: Vec<Arc<str>>,
    },
    /// Downloads these pictures for the disk cache alone, decoding none and
    /// holding none in memory: what a start prefetches so that the picker's
    /// first look finds its emoji kept. See [`Pictures::prefetch`].
    PrefetchPictures(Vec<String>),
    /// Uses a bot's button or select menu, or submits the form it opened,
    /// as the person just did. [`Event::InteractionSucceeded`],
    /// [`Event::InteractionFailed`], [`Event::InteractionModal`] or, with no
    /// word from Discord, [`Event::InteractionSettled`] follows, by its nonce.
    /// See `discord_text/interactions.rs`.
    Interact(Box<Interaction>),
    /// The commands of `room`: its server's command index, or its DM's,
    /// with the user-installed apps'. Sent only once the person types `/`,
    /// never ahead; the service keeps each index until Discord says it
    /// changed. [`Event::CommandIndex`] follows. See
    /// `discord_text/app_commands.rs`.
    CommandIndex {
        room: String,
    },
    /// Runs an app's command in `room`, as typed or chosen from a menu.
    /// [`Event::InteractionCreated`] follows once Discord passed it to the
    /// app, then [`Event::InteractionSucceeded`],
    /// [`Event::InteractionFailed`], [`Event::InteractionModal`] or
    /// [`Event::InteractionSettled`], by its nonce. See
    /// `discord_text/interactions.rs`.
    RunCommand(Box<CommandRun>),
    /// Asks an app for its choices for the option being typed, on a
    /// keystroke in it, once typing pauses for 300 ms.
    /// [`Event::AutocompleteChoices`] follows for the newest alone; an
    /// older one, or one the app didn't answer, gets nothing.
    Autocomplete(Box<CommandRun>),
    /// Hides the ephemeral message `item` in `room`, as Discord's "Dismiss
    /// message" does: only here, with no request, for good.
    DismissEphemeral {
        room: String,
        item: String,
    },
    /// The GIF picker's home: trending terms with a GIF each, and a GIF for
    /// "Trending GIFs"; [`Event::GifCategories`] follows.
    GifCategories,
    /// Fetches ahead the favourite GIFs at these addresses that are cheap to
    /// keep, videos and small files; a tile makes the others'
    /// thumbnails when it first shows. The list is the whole set: what's kept
    /// of a GIF no longer favourited goes.
    PrefetchFavorites(Vec<String>),
    /// GIFs for a search, or with `None` those trending; [`Event::Gifs`]
    /// follows.
    Gifs(Option<String>),
    /// Terms to search for instead of one; [`Event::GifSuggestions`] follows.
    GifSuggestions(String),
    /// Tell Discord's GIF provider a search for `query` led to the GIF `id`.
    GifPicked {
        id: String,
        query: String,
    },
    /// Fetch the account's favourite GIFs; [`Event::FavoriteGifs`] follows,
    /// after [`Event::DiscordEmojis`], from the same settings.
    FavoriteGifs,
    /// Fetch which servers and channels the account used, and when, as
    /// Discord's clients count them; [`Event::PlacesUsed`] follows.
    PlacesUsed,
    /// Keep these as the account's favourite GIFs, in place of the old.
    SetFavoriteGifs(Vec<FavoriteGif>),
    /// Keep these as the account's favourite emoji, in place of the old: each
    /// a custom emoji's id or a Unicode emoji's Discord name.
    SetFavoriteEmojis(Vec<String>),
    /// Keep these as the account's favourite stickers, in place of the old,
    /// by id.
    SetFavoriteStickers(Vec<String>),
    /// Download a GIF's picture and decode it to fit `width` by `height`;
    /// [`Event::GifPicture`] follows. A favourite's comes from a thumbnail
    /// kept on disk, made the first time.
    GifPicture {
        url: String,
        width: u32,
        height: u32,
        favorite: bool,
        cancelled: tokio::sync::watch::Receiver<bool>,
    },
    /// Discord's default sticker packs, as its own client offers them;
    /// [`Event::StickerPacks`] follows, and [`Event::KeptStickerPacks`] first
    /// when Icebreak kept them.
    StickerPacks,
    /// Download a sticker's picture and decode it for the picker's tile, a
    /// Lottie one drawn as it animates; [`Event::StickerPicture`] follows.
    StickerPicture {
        url: String,
    },
    /// Post sticker `id` in `room` as a message of its own, as Discord's
    /// client does, as a reply to timeline item `reply` when the composer
    /// replies to one (`quiet_reply`: without notifying its author); the
    /// gateway shows it.
    SendSticker {
        room: String,
        id: String,
        reply: Option<String>,
        quiet_reply: bool,
    },
    /// The members of a Discord role in the room's server, as far as they're known;
    /// [`Event::RoleMembers`] follows.
    RoleMembers {
        room: String,
        role: String,
    },
    /// Look for the room's members whose names start with `query`, beyond those
    /// listed; they arrive as [`Event::MemberMatches`]. Only Discord servers need it.
    SearchMembers {
        room: String,
        query: String,
    },
    /// Accept a Discord message request, or ignore it.
    AnswerRequest {
        room: String,
        accept: bool,
    },
    /// Load the regions offered for private calls.
    CallRegions,
    /// Change the region of an ongoing private call.
    SetCallRegion {
        room: String,
        region: String,
    },
    /// Decline a Discord DM call ringing this account.
    DeclineCall {
        room: String,
    },
    /// Send a Discord user a friend request or accept theirs, or with
    /// `add` false, ignore theirs or cancel this account's.
    Friend {
        user: String,
        add: bool,
    },
    /// Send a friend request to whoever has this Discord username;
    /// [`Event::FriendAdded`] follows.
    AddFriend {
        username: String,
    },
    /// Change how this account stands with a Discord user, from `location`
    /// in Discord's client, such as "ContextMenu"; ignoring sends none. The
    /// lists change when Discord confirms it; a failure comes back as
    /// [`Event::Error`].
    Relationship {
        user: String,
        change: RelationshipChange,
        location: &'static str,
    },
    /// Fetch this account's note on a Discord user; [`Event::Note`] follows.
    Note {
        user: String,
    },
    /// Set this account's note on a Discord user, or the nickname it gives a
    /// friend; empty clears it. [`Event::PersonSaved`] follows.
    SetNote {
        user: String,
        note: String,
    },
    SetNickname {
        user: String,
        nickname: String,
    },
    /// Learn of a Discord thread, by room id, so it lists while it's open,
    /// in place of the open room or `beside` it: Discord tells a user
    /// account only of the threads it's in. [`Event::ThreadOpened`] follows.
    OpenThread {
        room: String,
        beside: bool,
    },
    /// Close a Discord DM; the DM list changes when Discord confirms it.
    CloseDm {
        room: String,
    },
    /// A Discord DM's or server channel's pinned messages; [`Event::Pins`]
    /// follows.
    Pins {
        room: String,
    },
    /// A Discord DM's or channel's newest [`PEEK_MESSAGES`], to peek at
    /// without opening or reading it; [`Event::Peeked`] follows. A channel
    /// kept in memory and up to date answers from there; any other is asked
    /// for that many once, and nothing of them is kept.
    Peek {
        room: String,
    },
    /// A Discord DM's or channel's unread messages, for the inbox's
    /// Unreads tab: the oldest [`INBOX_UNREADS`] after `after`, the last
    /// item read there, or its newest that many without one;
    /// [`Event::Unreads`] follows. Nothing is opened, read or kept.
    Unreads {
        room: String,
        after: Option<String>,
    },
    /// This account's recent mentions, the newest first, of the kinds and
    /// from the server the query asks for: Discord's Mentions inbox;
    /// [`Event::RecentMentions`] follows.
    RecentMentions(MentionsQuery),
    /// A page of a Discord server channel's threads, by its room id, as its
    /// list of threads or forum shows them: the archived ones from the
    /// `offset`th, or with a `query`, those of any kind whose name it finds;
    /// in a forum, those with some of its `tags`, or all with `match_all`.
    /// [`Event::Threads`] follows.
    Threads {
        room: String,
        query: Option<String>,
        tags: Vec<String>,
        match_all: bool,
        offset: u32,
    },
    /// The list of threads closed: forget what it found.
    CloseThreads,
    /// A Discord forum, by its room id, shows: hear of its posts as they
    /// come.
    ViewForum {
        room: String,
    },
    /// The first messages of a Discord forum's posts, by room id, as their
    /// cards show them, at most ten; [`Event::Posts`] follows.
    Posts {
        room: String,
        posts: Vec<String>,
    },
    /// Start a thread in a Discord server channel, by its room id: from its
    /// `message`, by item, or from none, a `private` one or not, from
    /// `location` in Discord's client, such as "Message".
    /// [`Event::ThreadStarted`] follows.
    StartThread {
        room: String,
        message: Option<String>,
        name: String,
        private: bool,
        location: &'static str,
    },
    /// Post in a Discord forum, by its room id: a post named `title` with
    /// the forum's tags by id, and a first message of `body` and `files`.
    /// [`Event::ForumPosted`] follows.
    PostInForum {
        room: String,
        title: String,
        tags: Vec<String>,
        body: String,
        files: Vec<OutgoingFile>,
    },
    /// List the accounts linked to the Discord account and the apps it
    /// authorized; [`Event::ConnectedAppsLoaded`] follows.
    LoadConnectedApps,
    /// Show a linked account on the profile or not, or what it does as the
    /// status or not; [`Event::LinkedAccountChanged`] follows.
    SetLinkedAccount {
        kind: String,
        id: String,
        on_profile: Option<bool>,
        show_activity: Option<bool>,
    },
    /// Unlink an account; [`Event::LinkedAccountChanged`] follows.
    RemoveLinkedAccount {
        kind: String,
        id: String,
    },
    /// Ask where to sign in to link an account of `kind`;
    /// [`Event::LinkAccountAt`] follows.
    LinkAccount {
        kind: String,
    },
    /// Take back an app's authorization, by its id; [`Event::Deauthorized`]
    /// follows.
    Deauthorize {
        id: String,
    },
    /// Load a Discord server's onboarding prompts and/or membership
    /// verification form; [`Event::OnboardingLoaded`] follows.
    LoadOnboarding {
        server: String,
        prompts: bool,
        verification: bool,
    },
    /// Submit onboarding answers and/or membership verification form for a
    /// Discord server; [`Event::OnboardingSubmitted`] follows.
    SubmitOnboarding {
        server: String,
        onboarding: Option<Box<OnboardingSubmission>>,
        verification: Option<Box<VerificationForm>>,
    },
    /// Look for messages a search box's `query`, filters and all, finds: in
    /// a Discord DM, by its room id, or a server, by its server id; a page
    /// in `sort`'s order from the `offset`th found. [`Event::Found`]
    /// follows, more than once while Discord indexes what's searched.
    Search {
        place: String,
        query: String,
        sort: SearchSort,
        offset: u32,
    },
    /// Fetch public servers for Server Discovery; [`Event::DiscoverLoaded`] follows.
    DiscoverServers {
        category: Option<u32>,
        query: String,
        offset: u32,
    },
    /// Read and shape an icon file chosen for a new server;
    /// [`Event::ServerCreateIconRead`] follows.
    ReadServerCreateIcon(std::path::PathBuf),
    /// Create a new Discord server (`POST /guilds`); [`Event::ServerCreated`] follows.
    CreateServer {
        name: String,
        icon: Option<PickedPicture>,
    },
    /// Make a Discord group DM with these users, or with `room`, add them to
    /// that group; [`Event::GroupChanged`] follows.
    AddToGroup {
        room: Option<String>,
        users: Vec<String>,
    },
    /// Read and shape a chosen group DM icon file off the UI thread;
    /// [`Event::GroupIconRead`] follows.
    ReadGroupIcon(std::path::PathBuf),
    /// Rename a Discord group DM and/or change or remove its icon;
    /// [`Event::GroupEdited`] follows.
    EditGroupDm {
        room: String,
        name: Option<String>,
        icon: Option<Option<PickedPicture>>,
    },
    /// Start recording a Discord voice message from `device` (or default mic).
    StartVoiceRecording {
        room: String,
        device: Option<String>,
    },
    /// Cancel and discard the active voice message recording.
    CancelVoiceRecording,
    /// Stop the active recording for `room`, upload, and send as a voice message.
    SendVoiceRecording {
        room: String,
        reply_to: Option<String>,
        reply_ping: bool,
    },
    /// Remove a member from a Discord group DM owned by this account;
    /// [`Event::PersonSaved`] follows.
    RemoveFromGroup {
        room: String,
        user: String,
    },
    /// Transfer ownership of a Discord group DM to another member;
    /// [`Event::PersonSaved`] follows.
    TransferGroupOwnership {
        room: String,
        user: String,
    },
    /// Mute a Discord DM or group DM, or unmute it.
    Mute {
        room: String,
        muting: Muting,
    },
    /// Change this account's notification settings for a Discord server,
    /// by its server id, or a channel or category in it, by its room id.
    /// Snapshots show the change once Discord confirms it; a failure comes
    /// back as [`Event::Error`].
    Notifications {
        place: String,
        change: NotificationChange,
    },
    /// Make the same change to the notification settings of several Discord
    /// servers, by their server ids, in one request, as a rail folder's menu
    /// does for its servers. Snapshots show it once Discord confirms it; a
    /// failure comes back as [`Event::Error`].
    ThreadNotifications {
        room: String,
        change: NotificationChange,
    },
    FolderNotifications {
        servers: Vec<String>,
        change: NotificationChange,
    },
    /// Mark a Discord channel, by its room id, unread after the message
    /// `last`, a snowflake, with `mentions` of the messages after it calling
    /// on this account, in Icebreak and with `sync` on Discord, as Mark
    /// Unread in a message's menu does.
    MarkUnread {
        room: String,
        last: u64,
        mentions: u64,
        sync: bool,
    },
    /// Join a Discord thread, by its room id, or leave it with `join`
    /// false, from the menu Discord's client names `location`; snapshots
    /// show it once Discord confirms it, and a failure comes back as
    /// [`Event::Error`].
    JoinThread {
        room: String,
        join: bool,
        location: &'static str,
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
    /// Set the flags of this account's override for a Discord server's
    /// channel, by its room id, which pins it to the top of the channel
    /// list or unpins it; snapshots show it once Discord confirms it, and a
    /// failure comes back as [`Event::Error`].
    PinChannel {
        room: String,
        flags: u64,
    },
    /// Set the flags of this account's override for a Discord server's
    /// channel or category, by its room id, which add it to the channel
    /// list or remove it; snapshots show it once Discord confirms it, and a
    /// failure comes back as [`Event::Error`].
    FollowChannel {
        room: String,
        flags: u64,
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
    /// for any number; [`Event::InviteMade`] follows.
    CreateInvite {
        room: String,
        max_age: u32,
        max_uses: u32,
    },
    /// Invite a Discord user to a server: make an invite to its channel,
    /// by its room id, that works once and lasts a day, and send its link
    /// in a message to their DM, opening the DM if need be;
    /// [`Event::InviteSent`] follows.
    SendInvite {
        user: String,
        room: String,
    },
    /// Look up an invite to a Discord server by its code, before joining
    /// by it; `typed` is what someone typed into Join a Server, if they
    /// did. [`Event::InviteResolved`] follows.
    ResolveInvite {
        code: String,
        typed: Option<String>,
    },
    /// Join a Discord server by the invite `preview` shows, from Join a
    /// Server, or from a clicked invite link with `from_link`.
    /// [`Event::JoinCaptcha`] follows for each captcha Discord asks for
    /// first, and then [`Event::ServerJoined`].
    JoinServer {
        // Boxed: it's the largest command by far.
        preview: Box<InvitePreview>,
        from_link: bool,
    },
    /// Look up a Discord server's scheduled event by its server and
    /// event ids, with whether this account is interested in it.
    /// [`Event::EventResolved`] follows.
    ResolveEvent {
        guild: String,
        event: String,
    },
    /// Mark this account interested in the scheduled event `preview`
    /// shows, or no longer interested in it.
    /// [`Event::EventInterestSet`] follows.
    SetEventInterest {
        preview: Box<EventPreview>,
        interested: bool,
    },
    /// Look up a Discord gift by its code, before offering to redeem
    /// it. [`Event::GiftResolved`] follows.
    ResolveGift {
        code: String,
    },
    /// Redeem the Discord gift with this code for this account, in the
    /// room `room` names when its link was opened in one.
    /// [`Event::GiftRedeemed`] follows.
    RedeemGift {
        code: String,
        room: Option<String>,
    },
    /// Look up what authorizing a Discord application from the link
    /// whose query this is would do. [`Event::OAuthResolved`] follows.
    ResolveOAuth {
        query: String,
    },
    /// Authorize the application the link whose query this is names,
    /// in the server by its Discord id when it installs to one.
    /// [`Event::OAuthAuthorized`] follows.
    AuthorizeOAuth {
        query: String,
        guild: Option<String>,
    },
    /// Make a channel or category in a Discord server, by its server id,
    /// inside the category `parent` names by its room id, or a copy of
    /// `copy_of`'s channel, by its room id, with these settings;
    /// [`Event::ChannelSaved`] follows with the new one's room id.
    CreateChannel {
        server: String,
        kind: ChannelKind,
        parent: Option<String>,
        copy_of: Option<String>,
        settings: Box<ChannelSettings>,
    },
    /// A Discord channel's or category's settings, by its room id, for its
    /// dialog; [`Event::ChannelLoaded`] follows.
    ChannelSettings {
        room: String,
        voice: bool,
    },
    /// Change a Discord channel's or category's settings, or delete it;
    /// [`Event::ChannelSaved`] follows.
    EditThread {
        room: String,
        edit: ThreadEdit,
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
    /// [`Event::OverwritesChanged`] follows.
    ChangeOverwrites {
        room: String,
        change: OverwriteChange,
    },
    /// The names of members a channel's overwrites are for, by their user
    /// ids; [`Event::OverwriteNames`] follows.
    OverwriteNames {
        room: String,
        members: Vec<String>,
    },
    /// Leave a Discord server, by its server id; [`Event::Left`] follows.
    LeaveServer {
        server: String,
    },
    /// Save a Discord server's privacy settings (DMs, message requests,
    /// activity status, activity joining); [`Event::ServerPrivacySaved`] follows.
    SetServerPrivacy {
        server: String,
        privacy: ServerPrivacy,
    },
    /// Leave a Discord group DM, by its room id, telling its other members
    /// or not; [`Event::Left`] follows, and its CHANNEL_DELETE takes it out
    /// of the DM list.
    LeaveGroup {
        room: String,
        silent: bool,
    },
    /// Delete a Discord server this account owns, confirming with
    /// two-factor authentication if Discord asks; [`Event::ServerDeleted`]
    /// follows.
    DeleteServer {
        server: String,
    },
    /// Give a Discord server this account owns to a member, by user id,
    /// with the code Discord emailed or none, confirming with two-factor
    /// authentication if Discord asks; [`Event::ServerTransferred`]
    /// follows.
    TransferServer {
        server: String,
        user: String,
        code: Option<String>,
    },
    /// Have Discord email the code that gives a server away;
    /// [`Event::ServerPincodeSent`] follows.
    SendServerPincode {
        server: String,
    },
    /// Set the Discord custom status, or clear it with `None`;
    /// [`Event::CustomStatusSet`] follows.
    SetCustomStatus(Option<CustomStatus>),
    /// Set the Discord status: `online`, `idle`, `dnd` or `invisible`;
    /// [`Event::StatusSet`] follows.
    SetStatus(AccountPresence),
    /// Adds a Discord channel, DM or group DM to the account's Favorites, or
    /// takes it off; [`Event::ChannelFavorited`] follows.
    FavoriteChannel {
        room: String,
        favorite: bool,
    },
    /// Places a server in a folder or moves a server or folder beside a tile.
    FileServer {
        server: String,
        source_folder: bool,
        target: String,
        folder: bool,
        before: Option<bool>,
    },
    /// Share the game the Discord account plays, or stop;
    /// [`Event::ShowGameSet`] follows.
    ShowGame(bool),
    /// Set how loud the soundboard plays, as Discord keeps it, from 0 to
    /// 100; [`Event::SoundboardVolumeSet`] follows.
    SoundboardVolume(f32),
    /// List every sound the account may join calls with;
    /// [`Event::SoundCatalog`] follows.
    SoundCatalog,
    /// Set the sound that plays as the account joins a voice channel of
    /// `server`, or of every server without one of its own, or take it
    /// away; `sound` is its id and its own server's, none for Discord's
    /// own. [`Event::JoinSoundSet`] follows.
    SetJoinSound {
        server: Option<String>,
        sound: Option<(String, Option<String>)>,
    },
    /// Nobody has used Icebreak since then, in Unix milliseconds, or someone is
    /// using it again; Discord goes AFK, and idle if `show_idle`, as its web
    /// client does, after `idle_after_ms` when a plugin set one
    /// (`presence.idle_options`; 0 never shows idle).
    Inactive {
        since: Option<u64>,
        show_idle: bool,
        idle_after_ms: Option<u64>,
    },
    /// Connect the Discord account that is active on this device, in place
    /// of the one running: after linking another, which becomes the active
    /// one. [`Event::DiscordAccounts`] follows.
    Start,
    /// Retry a disconnected gateway without resetting its limits.
    Reconnect,
    /// Make the linked Discord account with this id the active one and
    /// connect it in place of the one running; [`Event::DiscordSwitched`]
    /// and [`Event::DiscordAccounts`] follow, or [`Event::Error`] when it
    /// can't.
    SwitchAccount(String),
    /// Forget the linked Discord account with this id on this device, ending
    /// its session on Discord if Icebreak's QR login made it.
    /// [`Event::DiscordAccounts`] follows; so does [`Event::DiscordSwitched`]
    /// when it was the active one and another takes its place, or
    /// [`Event::DiscordUnlinked`] when it was the last, then
    /// [`Event::DiscordSessionKept`] for a pasted token.
    RemoveAccount(String),
    /// Forget every linked Discord account on this device, ending the
    /// running one's session on Discord if Icebreak's QR login made it;
    /// [`Event::DiscordUnlinked`] follows, then [`Event::DiscordSessionKept`]
    /// for a pasted token.
    Unlink,
    /// Change a member of a Discord server, by its server id; a nickname,
    /// a timeout, a kick or a ban answers with [`Event::PersonSaved`], and
    /// a role with [`Event::Error`] when it fails.
    Member {
        server: String,
        user: String,
        change: MemberChange,
    },
    /// Fetch a Discord user's profile, as a member of a room's server or as
    /// the other person in a DM. It comes back as [`Event::Profile`], and
    /// the effect it names as [`Event::ProfileEffect`] when `effect` asks
    /// for it; without, the shop isn't asked what the effect is made of.
    /// Its frame comes with it, or as [`Event::ProfileFrame`] the first time,
    /// when `frame` asks for it. The levels of its badges come as
    /// [`Event::BadgeLevels`] when `badges` asks for them; without, they
    /// aren't asked for.
    Profile {
        room: String,
        user: String,
        effect: bool,
        frame: bool,
        badges: bool,
    },
    /// Download server icons and avatars by address. Each that arrives comes
    /// back as [`Event::Picture`]; one that fails doesn't.
    Pictures(Vec<String>),
    /// Calls off the downloads of these pictures, asked for with
    /// [`DiscordCommand::Pictures`], that haven't come yet: nothing will show
    /// them.
    CancelPictures(Vec<String>),
    /// Drop the cache's references to decoded previews. Rows still on
    /// screen keep their own pictures.
    ReleasePreviews,
    /// A Discord wishlist by its id; [`Event::Wishlist`] follows.
    Wishlist {
        id: String,
    },
    /// Name the games and applications on someone's board, read-only;
    /// [`Event::ProfileBoard`] follows.
    ProfileBoard {
        user: String,
        widgets: Vec<ProfileWidget>,
    },
    /// What someone did lately, read-only; [`Event::ProfileRecent`] follows.
    ProfileRecent {
        user: String,
    },
    /// The addresses of someone's Rich Presence buttons, by the activity's
    /// session and application, read-only, as a click on one that came
    /// without its address asks; [`Event::ActivityLinks`] follows.
    ActivityLinks {
        user: String,
        session: String,
        application: String,
    },
    /// This account's profile for its editor: in a Discord server, by its
    /// server id, or its main profile; [`Event::OwnProfile`] follows.
    OwnProfile {
        server: Option<String>,
    },
    /// Read the picture at `path` for a profile, as Discord takes it, with
    /// a preview; [`Event::ProfilePicture`] follows.
    ProfilePicture {
        kind: ProfilePicture,
        path: PathBuf,
    },
    /// Change this account's profile in a Discord server, by its server
    /// id, or its main profile; [`Event::ProfileSaved`] follows.
    SaveProfile {
        server: Option<String>,
        change: Box<ProfileChange>,
    },
    /// Change this account's Discord username with its current password;
    /// [`Event::UsernameChanged`] follows.
    ChangeUsername {
        username: String,
        password: String,
    },
    /// Confirm a request Discord held back for two-factor authentication,
    /// by its prompt's id, with a code, password or backup code;
    /// [`Event::MfaFinished`] follows, and the request goes again.
    FinishMfa {
        id: u64,
        method: MfaMethod,
        code: String,
    },
    /// Have Discord text a code for a prompt; [`Event::MfaTexted`] follows.
    TextMfa(u64),
    /// Give up on a prompt; the request waiting on it fails.
    CancelMfa(u64),
    /// A page of a Discord server's settings, by its server id, as it
    /// opens; [`Event::ServerSettingsLoaded`] follows.
    ServerSettings {
        server: String,
        section: SettingsSection,
    },
    /// Read the picture at `path` for a server, as Discord takes it, with a
    /// preview; [`Event::ServerPicture`] follows.
    ServerPicture {
        kind: ServerPicture,
        path: PathBuf,
    },
    /// Save what changed on a page of a Discord server's settings;
    /// [`Event::ServerSettingsSaved`] follows.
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
    /// A page of a Discord server's audit log; [`Event::AuditLogLoaded`]
    /// follows.
    AuditLog {
        server: String,
        query: AuditQuery,
    },
    /// A chunk of a Discord server's members, as Members searches them;
    /// [`Event::MembersFound`] follows, after [`Event::MembersIndexing`]
    /// while Discord indexes the server.
    Members {
        server: String,
        query: MembersQuery,
    },
    /// What Invites asks of Discord; [`Event::InvitesLoaded`],
    /// [`Event::InviteRevoked`] or [`Event::ServerPaused`] follows.
    Invites {
        server: String,
        action: InvitesAction,
    },
    /// What Emoji asks of Discord; [`Event::EmojisChanged`] follows.
    Emoji {
        server: String,
        action: EmojiAction,
    },
    /// A server's preview, for the card that an emoji of it opens: how many of
    /// its members are online, and whether Discover lists it.
    /// [`Event::ServerPreview`] follows.
    ServerPreview {
        server: String,
    },
    /// The profile of the server a server tag is from, for the tag's card.
    /// [`Event::TagServer`] follows.
    TagServer {
        server: String,
    },
    /// What Stickers asks of Discord; [`Event::StickersChanged`] follows.
    Stickers {
        server: String,
        /// Boxed: a new sticker's form and file would make every command
        /// bigger.
        action: Box<StickerAction>,
    },
    /// What Soundboard in Server Settings asks of Discord;
    /// [`Event::SoundboardChanged`] follows.
    SoundboardAdmin {
        server: String,
        action: Box<SoundAction>,
    },
    /// Read an MP3 or OGG file chosen for a new server soundboard sound;
    /// [`Event::ServerSoundFile`] follows.
    ServerSoundFile {
        path: PathBuf,
    },
    /// Ask Discord for Integrations: the server's webhooks when `webhooks`,
    /// its bots and apps when `integrations`;
    /// [`Event::ServerSettingsLoaded`] follows.
    ServerIntegrations {
        server: String,
        webhooks: bool,
        integrations: bool,
    },
    /// What Integrations or Server Template in Server Settings asks of
    /// Discord; [`Event::ServerSettingsExtraDone`] follows.
    ServerSettingsExtra {
        server: String,
        action: Box<ServerSettingsExtraAction>,
    },
}
