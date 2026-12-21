use super::*;

pub enum Event {
    /// A bot answered an interaction with a form, as Discord sent it, with
    /// the interaction's `nonce`.
    InteractionModal(serde_json::Value),
    /// Discord or the bot refused the interaction with this nonce, and why,
    /// in words to show.
    InteractionFailed {
        nonce: String,
        reason: String,
    },
    /// The bot answered the interaction with this nonce.
    InteractionSucceeded(String),
    /// Discord took the interaction with this nonce but said nothing more of
    /// it in time, as across a reconnect.
    InteractionSettled(String),
    /// Discord passed the interaction with this nonce to its app, which gave
    /// it `id`: the answer's message names it in `interaction_metadata`
    /// ([`ChatMessage::interaction`]), which ends a command's "Sending
    /// command…" row.
    InteractionCreated {
        nonce: String,
        id: String,
    },
    /// The commands of `room`'s indexes, its server's or DM's merged with
    /// the account's own, or why they couldn't be fetched. Which of them
    /// the person may use there is `Application::slash_commands`'s to say.
    CommandIndex {
        room: String,
        index: Result<Arc<CommandIndex>, String>,
    },
    /// A server's command index is out of date, and those of the DMs with
    /// its bots, or with none every index: the next use asks again.
    CommandIndexChanged {
        guild: Option<String>,
    },
    /// An app's choices for the option being typed, for the autocomplete
    /// with this nonce, the newest, as Discord sent them: `{name, value}`
    /// each.
    AutocompleteChoices {
        nonce: String,
        choices: serde_json::Value,
    },
    /// The GIF picker's home, or why it couldn't load.
    GifCategories(Result<(Vec<GifCategory>, Option<Gif>), String>),
    /// GIFs for a search, or with `None` those trending, or why not.
    Gifs {
        query: Option<String>,
        result: Result<Vec<Gif>, String>,
    },
    GifSuggestions {
        query: String,
        terms: Vec<String>,
    },
    /// The account's favourite GIFs, all of them, as fetched or as another
    /// client changed them; or why they couldn't be fetched.
    FavoriteGifs(Result<Vec<FavoriteGif>, String>),
    /// The favourite GIFs as Icebreak last saw them, to show until Discord's
    /// come.
    KeptFavoriteGifs(Vec<FavoriteGif>),
    /// The Discord servers and channels the account used, by id, as fetched
    /// or as another client counted them; or why they couldn't be fetched.
    PlacesUsed(Result<Vec<(String, PlaceUses)>, String>),
    /// The account's favourite emoji and the emoji it uses, as fetched or as
    /// another client changed them.
    DiscordEmojis(DiscordEmojis),
    /// A GIF's picture, or none when it failed.
    GifPicture {
        url: String,
        picture: Option<Arc<Picture>>,
    },
    /// Discord's default sticker packs, or why they couldn't be fetched.
    StickerPacks(Result<Vec<StickerCollection>, String>),
    /// The default sticker packs Icebreak kept, to show until Discord's come.
    KeptStickerPacks(Vec<StickerCollection>),
    /// A sticker's picture for the picker's tile, or none when it failed.
    StickerPicture {
        url: String,
        picture: Option<Arc<Picture>>,
    },
    /// A sticker was sent, or why it couldn't be.
    StickerSent {
        room: String,
        result: Result<(), String>,
    },
    Voice(voice::State),
    /// A profile [`DiscordCommand::Profile`] asked for, or why Discord didn't give it.
    Profile {
        user: String,
        result: Result<Profile, String>,
    },
    /// The badges of a profile [`Event::Profile`] brought, now with the levels
    /// their tooltips show, which Discord answers after the profile.
    BadgeLevels {
        user: String,
        badges: Vec<ProfileBadge>,
    },
    /// The layers of a profile effect a [`Profile::effect`] names.
    ProfileEffect(Arc<ProfileEffect>),
    /// Someone's presence in the server their open profile is from, which
    /// Discord answers apart from the profile.
    ProfilePresence {
        user: String,
        presence: Presence,
        activity: Option<String>,
        activities: Activities,
    },
    /// The layers of the frame of `user`'s profile, which the shop
    /// described after [`Event::Profile`] came.
    ProfileFrame {
        user: String,
        frame: Arc<[ProfileFrameLayer]>,
    },
    /// The Activity panel's feed, in Discord's order; empty if it can't be had.
    ActivityFeed(Arc<[FeedEntry]>),
    /// It's time to ask for the Activity panel's feed again.
    ActivityFeedDue,
    /// The answer to [`DiscordCommand::ActivityPeople`].
    ActivityPeople {
        room: String,
        people: Arc<[FeedPerson]>,
    },
    /// The wishlist [`DiscordCommand::Wishlist`] asked for, as it turned out.
    Wishlist {
        id: String,
        wishlist: Wishlist,
    },
    /// The board [`DiscordCommand::ProfileBoard`] named, with what Discord
    /// didn't say left as it was.
    ProfileBoard {
        user: String,
        widgets: Vec<ProfileWidget>,
    },
    /// What [`DiscordCommand::ProfileRecent`] found; nothing if Discord didn't say.
    ProfileRecent {
        user: String,
        recent: Vec<RecentActivity>,
    },
    /// The addresses [`DiscordCommand::ActivityLinks`] asked for of `user`'s
    /// activity in `session` of `application`, in the buttons' order (none
    /// for a button Discord gave none), or why they didn't come.
    ActivityLinks {
        user: String,
        session: String,
        application: String,
        result: Result<Vec<Option<String>>, String>,
    },
    /// The profile Icebreak kept of someone [`DiscordCommand::Profile`] asked
    /// for, to show until [`Event::Profile`] comes.
    KeptProfile {
        user: String,
        profile: Profile,
    },
    /// Discord's servers, voice channels and who is in them.
    #[cfg(feature = "discord")]
    Discord(Arc<icebreak_discord_api::service::Snapshot>),
    /// The plugin system: a hook's answer or a plugin's state change from the
    /// bridge, or something a tap saw that a plugin subscribed to. It arrives
    /// by the same path as every other event, which is how a held send
    /// completes without anything polling for it.
    #[cfg(feature = "plugins")]
    Plugin(icebreak_plugin_types::News),
    /// How one Discord request made for a plugin met Discord's rate limits.
    #[cfg(feature = "plugins")]
    PluginRate {
        plugin: String,
        note: icebreak_plugin_types::Note,
    },
    /// The Discord session is about to publish these activities on the
    /// account: the plugins' `activity_pre_publish` chain may rewrite them,
    /// answered with [`DiscordCommand::PluginPresence`] under `id`.
    #[cfg(feature = "plugins")]
    PluginPresence {
        id: u64,
        activities: serde_json::Value,
    },
    /// The answer to a [`DiscordCommand::PluginAsk`], for the plugin's call.
    #[cfg(feature = "plugins")]
    PluginAnswered {
        plugin: String,
        call: u64,
        answer: icebreak_plugin_api::call::HostReturn,
    },
    /// What the linked Spotify plays, from the song the session shares, for a
    /// plugin's `spotify_state`.
    #[cfg(feature = "plugins")]
    SpotifyShared(serde_json::Value),
    /// The video [`Command::PlayVideo`] plays, as it changes; none once it stops.
    Video(Option<Video>),
    /// The voice message [`Command::PlayVoiceMessage`] plays, as it
    /// changes; none once it stops.
    VoiceMessage(Option<VoicePlayback>),
    /// An image [`Command::ViewImage`] asked for, or why it can't show.
    Image {
        request: u64,
        room: String,
        item: String,
        index: usize,
        picture: Result<Arc<Picture>, &'static str>,
    },
    /// A new message to notify the person of.
    Notify(Notification),
    /// A role's name, colour and the members known to have it.
    RoleMembers {
        room: String,
        role: String,
        name: String,
        color: Option<u32>,
        members: Vec<ChatMember>,
    },
    /// People to start a DM with, from Discord or from Matrix.
    People {
        query: String,
        discord: bool,
        people: Vec<Contact>,
    },
    /// The DM [`Command::StartDm`] asked for, by room id, or why it couldn't start.
    DmStarted(Result<String, String>),
    /// Whether [`DiscordCommand::OpenThread`] learned of the thread, which
    /// lists once the next snapshot comes, or why not.
    ThreadOpened {
        room: String,
        result: Result<(), String>,
    },
    /// Whether [`DiscordCommand::AddFriend`]'s request went: to whom, or why not.
    FriendAdded(Result<String, String>),
    /// [`DiscordCommand::Note`]'s note, empty for none, or why it didn't come.
    Note {
        user: String,
        result: Result<String, String>,
    },
    /// Whether [`DiscordCommand::SetNote`] or [`DiscordCommand::SetNickname`]
    /// saved it, or why not.
    PersonSaved(Result<(), String>),
    /// Whether [`DiscordCommand::SetCustomStatus`] changed it, or why not.
    CustomStatusSet(Result<(), String>),
    /// Whether [`DiscordCommand::SetStatus`] changed it, or why not.
    StatusSet(Result<(), String>),
    /// Whether the account's server folders were saved.
    ServerFiled(Result<(), String>),
    /// Whether [`DiscordCommand::FavoriteChannel`] was saved, or why not.
    ChannelFavorited(Result<(), String>),
    /// Whether [`DiscordCommand::ShowGame`] changed it, or why not.
    ShowGameSet(Result<(), String>),
    /// Whether [`DiscordCommand::SoundboardVolume`] changed it, or why not.
    SoundboardVolumeSet(Result<(), String>),
    /// [`DiscordCommand::SoundCatalog`]'s sounds, in groups as the
    /// soundboard shows them, or why they didn't come.
    SoundCatalog(Result<Arc<[icebreak_model::voice::SoundGroup]>, String>),
    /// Whether [`DiscordCommand::SetJoinSound`] changed it, or why not.
    JoinSoundSet(Result<(), String>),
    /// [`DiscordCommand::Unlink`] forgot the account, or
    /// [`DiscordCommand::RemoveAccount`] forgot the last one.
    DiscordUnlinked,
    /// The Discord accounts linked on this device, and which is active. Sent
    /// when Icebreak starts with any, and after each change to them.
    DiscordAccounts {
        accounts: Vec<DiscordAccount>,
        /// The active account's id; empty when none is linked.
        active: String,
    },
    /// The active Discord account is another now: what Icebreak showed of the
    /// one before belongs to it no longer.
    DiscordSwitched,
    /// The account just unlinked, or signed out of, with none left, was
    /// linked with a pasted token, or before Icebreak kept how, so its session
    /// stays signed in: a pasted token's is the app or browser it came from.
    DiscordSessionKept,
    /// [`DiscordCommand::Peek`]'s messages, oldest first, or why they didn't
    /// come.
    Peeked {
        room: String,
        result: Result<Vec<ChatMessage>, String>,
    },
    /// [`DiscordCommand::Unreads`]'s messages, or why they didn't come.
    Unreads {
        room: String,
        result: Result<UnreadPage, String>,
    },
    /// [`DiscordCommand::Pins`]'s messages, the latest pinned first, or why
    /// they didn't come.
    Pins {
        room: String,
        result: Result<Vec<ChatMessage>, String>,
    },
    /// [`DiscordCommand::RecentMentions`]'s messages for `query`, each with
    /// its room, the newest first, or why they didn't come.
    RecentMentions {
        query: MentionsQuery,
        result: Result<Vec<(String, ChatMessage)>, String>,
    },
    /// [`DiscordCommand::StartThread`]'s thread, by room id, in the channel
    /// `room`, or why it didn't start.
    ThreadStarted {
        room: String,
        result: Result<String, String>,
    },
    /// [`DiscordCommand::PostInForum`]'s post, by room id, in the forum
    /// `room`, or why it wasn't made.
    ForumPosted {
        room: String,
        result: Result<String, String>,
    },
    /// [`DiscordCommand::Threads`]'s page, and whether Discord has more
    /// after it, or why it didn't come.
    Threads {
        room: String,
        query: Option<String>,
        tags: Vec<String>,
        offset: u32,
        result: Result<(Vec<ListedThread>, bool), String>,
        /// In a forum, its posts' first messages.
        starters: PostStarters,
    },
    /// [`DiscordCommand::Posts`]'s first messages in the forum `room`, or
    /// why they didn't come.
    Posts {
        room: String,
        result: Result<PostStarters, String>,
    },
    /// What [`DiscordCommand::Search`] came to, or why it couldn't search.
    Found {
        place: String,
        query: String,
        sort: SearchSort,
        offset: u32,
        result: Result<Searched, String>,
    },
    /// The open Discord channel's topic, when it opens and when it changes;
    /// none when it has none.
    Topic {
        room: String,
        topic: Option<Arc<Topic>>,
    },
    /// One page of discoverable servers from [`DiscordCommand::DiscoverServers`].
    DiscoverLoaded {
        category: Option<u32>,
        query: String,
        offset: u32,
        result: Result<DiscoveryPage, String>,
    },
    /// The icon read by [`DiscordCommand::ReadServerCreateIcon`].
    ServerCreateIconRead(Result<PickedPicture, String>),
    /// The server id created by [`DiscordCommand::CreateServer`], or an error.
    ServerCreated(Result<String, String>),
    /// The group [`DiscordCommand::AddToGroup`] made or added to, by room id,
    /// or why it couldn't.
    GroupChanged(Result<String, String>),
    /// The chosen group DM icon read by [`DiscordCommand::ReadGroupIcon`].
    GroupIconRead(Result<PickedPicture, String>),
    /// Whether [`DiscordCommand::EditGroupDm`] saved the group DM's name/icon.
    GroupEdited(Result<(), String>),
    /// Live elapsed time and recent amplitude bars while recording a voice message.
    VoiceRecordingProgress {
        room: String,
        duration_ms: u64,
        levels: Vec<u8>,
    },
    /// Voice recording finished sending, or failed to start/record/send.
    VoiceRecordingEnded(Result<(), String>),
    CallRegions(Result<Vec<VoiceRegion>, String>),
    /// A Discord channel's settings [`DiscordCommand::ChannelSettings`]
    /// asked for, by its room id, or why they didn't come.
    ChannelLoaded {
        room: String,
        result: Result<ChannelSettings, String>,
    },
    /// Whether Discord made, changed or deleted the channel a dialog asked
    /// it to: the room id of one it made, or why it didn't.
    ChannelSaved(Result<Option<String>, String>),
    /// Whether Discord took a [`DiscordCommand::ChangeOverwrites`], or why
    /// not.
    OverwritesChanged {
        room: String,
        result: Result<(), String>,
    },
    /// The members [`DiscordCommand::OverwriteNames`] asked about, named.
    OverwriteNames {
        room: String,
        members: Vec<RoleMember>,
    },
    /// This account's profile in a Discord server, by its server id, or
    /// its main profile, as [`DiscordCommand::OwnProfile`] asked, or why
    /// Discord didn't give it.
    OwnProfile {
        server: Option<String>,
        result: Result<OwnProfile, String>,
    },
    /// The picture [`DiscordCommand::ProfilePicture`] read, from `path`, or
    /// why it can't be one.
    ProfilePicture {
        kind: ProfilePicture,
        path: PathBuf,
        result: Result<PickedPicture, String>,
    },
    /// Whether Discord took the change to this account's profile in a
    /// server, or its main one, or why not.
    ProfileSaved {
        server: Option<String>,
        result: Result<(), String>,
    },
    /// Whether Discord accepted the new username, or why not.
    UsernameChanged(Result<String, String>),
    /// Discord holds a request back until this account confirms with
    /// two-factor authentication, by one of `methods` in Discord's order;
    /// [`DiscordCommand::FinishMfa`] or [`DiscordCommand::CancelMfa`]
    /// answers it by `id`.
    MfaRequired {
        id: u64,
        methods: Vec<MfaMethod>,
    },
    /// Whether Discord took a confirmation, or why not; the prompt stays
    /// open for another try when it didn't.
    MfaFinished {
        id: u64,
        result: Result<(), String>,
    },
    /// Where Discord texted a code for a prompt, or why it didn't.
    MfaTexted {
        id: u64,
        result: Result<String, String>,
    },
    /// A page of a Discord server's settings, by its server id, as
    /// [`DiscordCommand::ServerSettings`] asked, or why Discord didn't give
    /// it.
    ServerSettingsLoaded {
        server: String,
        section: SettingsSection,
        result: Result<ServerSettingsPage, String>,
    },
    /// The picture [`DiscordCommand::ServerPicture`] read, from `path`, or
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
    /// Outcome of [`DiscordCommand::ServerSettingsExtra`].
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
    /// The audit log page [`DiscordCommand::AuditLog`] asked for, or why
    /// Discord didn't send it.
    AuditLogLoaded {
        server: String,
        query: AuditQuery,
        result: Result<AuditLog, String>,
    },
    /// The members [`DiscordCommand::Members`] asked for, and how many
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
    /// it, as [`DiscordCommand::ServerPreview`] asked for the card of one of
    /// its emoji; or why Discord didn't answer.
    ServerPreview {
        server: String,
        result: Result<ServerPreview, String>,
    },
    /// What a server tag's card shows of the server it's from, as
    /// [`DiscordCommand::TagServer`] asked.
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
    /// The audio file [`DiscordCommand::ServerSoundFile`] read, or why it was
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
    /// The code of the invite [`DiscordCommand::CreateInvite`] made to a
    /// channel, by its room id, or why Discord made none.
    InviteMade {
        room: String,
        result: Result<String, String>,
    },
    /// Whether [`DiscordCommand::SendInvite`] sent a Discord user an
    /// invite to the channel by its room id, or why not.
    InviteSent {
        user: String,
        room: String,
        result: Result<(), String>,
    },
    /// What the invite [`DiscordCommand::ResolveInvite`] looked up by its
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
    /// Discord asked for a captcha on an API action: `Some(page)` opens the
    /// challenge in the browser, and `None` clears the waiting notice.
    Captcha(Option<String>),
    /// The server [`DiscordCommand::JoinServer`] joined by the invite with
    /// this code, or why it didn't.
    ServerJoined {
        code: String,
        result: Result<JoinedServer, String>,
    },
    /// What [`DiscordCommand::LoadConnectedApps`] found, or why not.
    ConnectedAppsLoaded(Result<ConnectedApps, String>),
    /// The linked account `kind`/`id` as Discord now has it, none once
    /// unlinked, or why it didn't change.
    LinkedAccountChanged {
        kind: String,
        id: String,
        result: Result<Option<LinkedAccount>, String>,
    },
    /// Where to sign in to link an account of `kind`, or why not.
    LinkAccountAt {
        kind: String,
        result: Result<String, String>,
    },
    /// Whether the app authorization `id` was taken back.
    Deauthorized {
        id: String,
        result: Result<(), String>,
    },
    /// What [`DiscordCommand::LoadOnboarding`] fetched for `server`.
    OnboardingLoaded {
        server: String,
        result: Result<OnboardingData, String>,
    },
    /// Whether [`DiscordCommand::SubmitOnboarding`] succeeded for `server`.
    OnboardingSubmitted {
        server: String,
        result: Result<(), String>,
    },
    /// What the scheduled event [`DiscordCommand::ResolveEvent`] looked
    /// up by its id shows, or why Discord showed nothing.
    EventResolved {
        event: String,
        result: Result<EventPreview, String>,
    },
    /// Whether [`DiscordCommand::SetEventInterest`] marked this account
    /// `interested` in the event with this id, or why it didn't.
    EventInterestSet {
        event: String,
        interested: bool,
        result: Result<(), String>,
    },
    /// What the gift [`DiscordCommand::ResolveGift`] looked up by its
    /// code shows, or why Discord showed nothing.
    GiftResolved {
        code: String,
        result: Result<GiftPreview, String>,
    },
    /// Whether [`DiscordCommand::RedeemGift`] redeemed the gift with
    /// this code, or why it didn't.
    GiftRedeemed {
        code: String,
        result: Result<(), String>,
    },
    /// What the authorization [`DiscordCommand::ResolveOAuth`] looked
    /// up by its link's query shows, or why Discord showed nothing.
    OAuthResolved {
        query: String,
        result: Result<OAuthPreview, String>,
    },
    /// The address [`DiscordCommand::AuthorizeOAuth`] sends the person
    /// to next, for the link with this query, or why it didn't.
    OAuthAuthorized {
        query: String,
        result: Result<String, String>,
    },
    /// The roles and groups a message in a room may mention.
    MentionGroups {
        room: String,
        groups: Vec<MentionGroup>,
    },
    /// Members whose names start with `query`, for mentioning.
    MemberMatches {
        room: String,
        query: String,
        members: Vec<ChatMember>,
    },
    /// Who else is typing in a room now, by name.
    Typing {
        room: String,
        names: Vec<String>,
    },
    /// A picture [`DiscordCommand::Pictures`] asked for, decoded.
    Picture {
        url: String,
        picture: Arc<Picture>,
    },
    Connected {
        user: String,
        trusted: bool,
        storage: &'static str,
    },
    Rooms(RoomIndex),
    Timeline {
        room: String,
        /// Shared, so a backend can send rows that didn't change again
        /// without copying them.
        messages: Vec<Arc<ChatMessage>>,
    },
    RoomError {
        room: String,
        message: String,
    },
    /// A page of history [`Command::Earlier`], [`Command::Later`] or
    /// [`Command::Around`] asked for, or a Discord channel's newest, is in
    /// the room's timeline, or why there's none.
    HistoryLoaded {
        room: String,
        direction: Direction,
        history: History,
    },
    /// The open room's joined members, by role and then name.
    Members {
        room: String,
        members: Result<Vec<ChatMember>, &'static str>,
    },
    /// A Discord server channel's member list: the members Discord sent,
    /// and where they fall in the list sized to its full count.
    MemberRows {
        room: String,
        members: Vec<ChatMember>,
        rows: MemberRows,
    },
    /// The send queue accepted or refused a message; delivery shows on its timeline item.
    SendResult {
        room: String,
        body: String,
        result: Result<(), &'static str>,
    },
    EditResult {
        room: String,
        item: String,
        result: Result<(), String>,
    },
    /// [`Command::Reactors`]'s page, or [`Command::Voters`]', or why it
    /// didn't come.
    Reactors {
        room: String,
        item: String,
        key: String,
        after: Option<String>,
        limit: u32,
        result: Result<Vec<Reactor>, String>,
    },
    /// [`Command::SendPoll`]'s poll went up in `room`, or why it didn't.
    PollPosted {
        room: String,
        result: Result<(), String>,
    },
    /// A message was forwarded to `room`, with the message added to it, or
    /// what fell short.
    Forwarded {
        request: u64,
        room: String,
        result: Result<(), ForwardFailure>,
    },
    /// A draft saved by an earlier run.
    Draft {
        room: String,
        body: String,
    },
    Saved {
        room: String,
        name: String,
        result: Result<(), &'static str>,
    },
    /// The picture [`Command::CopyAttachment`] downloaded: the file as it
    /// came, for the clipboard; or why it couldn't.
    Copied(Result<Vec<u8>, &'static str>),
    Trust {
        trusted: bool,
        error: Option<&'static str>,
    },
    Sync(bool),
    Error(String),
    LoggedOut,
    /// The plugin runtime changed what a plugin draws.
    #[cfg(feature = "plugins")]
    PluginSlot(icebreak_plugin_types::Output),
}
