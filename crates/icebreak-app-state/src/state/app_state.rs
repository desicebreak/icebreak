//! `AppState`: everything the window draws and most of what the areas read.

use super::*;
use icebreak_model::chat::{
    Activities, Blocked, ChannelFavorite, CustomStatus, FavoriteGif, Friend, FriendRequest,
    Playing, ServerPreview, Staged, TagServerAnswer, Topic, UnreadPage, Video, VoicePlayback,
    VoiceRegion, VoiceTuning,
};
use icebreak_model::voice::{SoundGroup, State};
use icebreak_protocol::chat::{AccountView, DiscordAccount};

#[derive(Default)]
pub struct AppState {
    /// Bots' controls and forms used, waiting for Discord's word.
    pub interactions: Interactions,
    /// The open room's apps' commands, once the person typed `/`.
    pub app_commands: AppCommands,
    /// A bot's form, open.
    pub interaction_modal: Option<InteractionModal>,
    /// The `/` picker and the app command being written in the composer.
    pub slash: slash::Slash,
    /// The message whose control last failed, and what its components say.
    pub interaction_failed: Option<(String, String)>,
    /// The choices of a bot's select menu, in a message or a form, open.
    pub select_menu: Option<SelectMenu>,
    pub voice: State,
    /// Discord is linked on this device and connected.
    pub discord_online: bool,
    /// Discord's connection ended and Icebreak stopped reconnecting, while
    /// it stays so.
    pub discord_stopped: Option<DiscordStopped>,
    pub call_regions: Option<Result<Vec<VoiceRegion>, String>>,
    /// The linked Discord account's user id.
    pub discord_user: Option<String>,
    /// Its status as its settings keep it: `online`, `idle`, `dnd` or
    /// `invisible`.
    pub discord_presence: Option<AccountPresence>,
    /// Its friends, by user id, and friend requests waiting for an answer.
    pub discord_friends: Arc<[String]>,
    /// Those it blocked, by name, and those it ignores, by user id and by name.
    pub discord_blocked: Arc<[Blocked]>,
    pub discord_ignored: Arc<[String]>,
    pub discord_ignored_list: Arc<[Blocked]>,
    /// What each signed-in account looks like now, as its network last
    /// published it, Matrix's first; see [`Self::view`].
    pub views: Vec<Arc<AccountView>>,
    /// DMs pinned to the top of the DM list on this device, by room id, the
    /// first pinned first.
    pub pinned: Vec<String>,
    pub person_dialog: Option<PersonDialog>,
    /// The invite dialog of a Discord server or channel, while it's open.
    pub invite: Option<InviteDialog>,
    /// Join a Server, while it's open.
    pub join: Option<JoinDialog>,
    pub create_server: Option<CreateServerDialog>,
    /// The application a clicked authorization link opened, while its
    /// dialog is open.
    pub oauth: Option<OAuthDialog>,
    /// The scheduled event a clicked event link opened, while its
    /// dialog is open.
    pub scheduled_event: Option<EventDialog>,
    /// The gift a clicked gift link opened, while its dialog is open.
    pub gift: Option<GiftDialog>,
    /// The codes of the gifts being redeemed, until Discord answers, so a
    /// dialog closed and opened again meanwhile shows the answer.
    pub redeeming_gifts: Vec<String>,
    /// The dialog that makes, changes or deletes a Discord channel or
    /// category, while it's open.
    pub channel_dialog: Option<ChannelDialog>,
    /// Asks before leaving a Discord server or group DM, while it's open.
    pub leave: Option<LeaveDialog>,
    /// A Discord server's privacy settings dialog, while it's open.
    pub server_privacy: Option<ServerPrivacyDialog>,
    /// Asks whether a channel dragged into a category takes its
    /// permissions, while it's open.
    pub move_sync: Option<MoveSync>,
    /// The editor of this account's Discord profile, its main one or one
    /// server's, while it's open; its pictures go when it closes.
    pub profile_editor: Option<ProfileEditor>,
    /// Counts changes to [`Self::profile_editor`], its opening and closing
    /// too, so a client can tell when what it made of it is out of date.
    pub profile_editor_changes: u64,
    /// A Discord server's settings, while they're open: the open page's,
    /// and only while it is.
    pub server_settings: Option<ServerSettings>,
    /// A Discord channel's or category's settings, while they're open.
    pub channel_settings: Option<ChannelSettingsScreen>,
    /// Requests Discord holds back for two-factor authentication, the
    /// first one's prompt showing.
    pub mfa: Vec<MfaPrompt>,
    /// The same friends by name, as the friends list shows them.
    pub friends: Arc<[Friend]>,
    pub friend_requests: Arc<[FriendRequest]>,
    /// The Discord account's custom status, while it lasts.
    pub custom_status: Option<CustomStatus>,
    /// Whether the Discord account shares the game it plays, and the game
    /// it shows.
    pub discord_show_game: bool,
    pub discord_playing: Option<Playing>,
    /// What the Discord account shows it's doing, on this device and its
    /// others, as its own profile shows it.
    pub discord_activities: Activities,
    /// How loud the Discord account's soundboard plays, as Discord keeps
    /// it: from 0 to 100, on its slider's curve.
    pub soundboard_volume: f32,
    /// The Discord account's join sounds: each one's server, none for
    /// every server without its own, then its sound's id and its sound's
    /// own server.
    pub join_sounds: Arc<[JoinSound]>,
    /// Every sound a join sound may be, once Settings asked for them.
    pub sound_catalog: Option<Arc<[SoundGroup]>>,
    /// A Discord account is linked on this device, whether or not it's
    /// connected, and linking one, while that's under way.
    pub discord_linked: bool,
    pub discord_link: Option<DiscordLink>,
    /// The Discord accounts linked on this device, in the order they were
    /// linked, and the active one's id, which is empty while none is.
    pub discord_accounts: Vec<DiscordAccount>,
    pub discord_active: String,
    pub manage_accounts: Option<ManageAccounts>,
    /// The account last unlinked was linked with a pasted token, whose
    /// session in the app or browser it came from stays signed in, as the
    /// sign-in screen says until linking starts again.
    pub discord_session_kept: bool,
    pub add_friend: Option<AddFriend>,
    /// A screen of the DM list open in place of a conversation.
    pub dm_screen: Option<DmScreen>,
    /// Loaded servers for Discord Server Discovery while open.
    pub discover: Option<DiscoverState>,
    /// Browse Channels, open in place of a server's conversation.
    pub browse: Option<BrowseChannels>,
    /// Server onboarding / membership verification flow, open in place of a
    /// server's conversation.
    pub onboarding: Option<OnboardingScreen>,
    /// Settings' Connected Apps: the accounts linked to the Discord account
    /// and the apps it authorized.
    pub connected_apps: ConnectedAppsPage,
    /// Whether a one-to-one DM shows its other person's profile beside it.
    pub profile_panel: bool,
    /// That profile, for the open DM. Shared, so a client can tell a
    /// profile that changed from the one it showed without comparing them.
    pub panel_profile: Option<Arc<ProfileView>>,
    pub status_editor: Option<StatusEditor>,
    /// Whether Discord channels hidden from this account are listed, locked.
    pub show_hidden_channels: bool,
    /// Reading a Discord channel in Icebreak marks it read on Discord too.
    pub sync_discord_reads: bool,
    /// Whether a new reply notifies the person it replies to, until it's
    /// switched for that reply.
    pub reply_ping: bool,
    /// Tracking parameters come out of the links in sent messages.
    pub strip_tracking: bool,
    /// Nameplates aren't fetched or shown, in member lists or on the
    /// account's card.
    pub hide_nameplates: bool,
    /// Messages from people this account blocked don't show at all, rather
    /// than collapsed.
    pub hide_blocked: bool,
    /// A call from someone's menu starts without asking first.
    pub skip_call_prompt: bool,
    /// The member list's Activity panel's feed, in Discord's order: what
    /// everyone this account knows is doing, not just one server.
    pub activity_feed: Arc<[icebreak_model::chat::FeedEntry]>,
    /// Who of that feed a room's panel may show, as last answered for it.
    pub activity_people: Option<(String, Arc<[icebreak_model::chat::FeedPerson]>)>,
    /// The panel shows its header alone.
    pub activity_cards_hidden: bool,
    /// Which of the cosmetics people wear show, and are fetched.
    pub cosmetics: Cosmetics,
    /// The plugin system, while it is on: `None` in a build without the
    /// feature, in a run started with `--no-plugins`, and until startup has
    /// read the store. Every tap in the send path, the event path and the
    /// menus checks it before it looks at anything else.
    #[cfg(feature = "plugins")]
    pub plugins: Option<Box<crate::plugins::PluginState>>,
    /// A plugin waiting on whether it may reach a site, while the dialog that
    /// asks is up. It lives here and not in the page, so the question outlives
    /// Settings and is asked wherever the person is looking.
    #[cfg(feature = "plugins")]
    pub plugin_consent: Option<crate::state::plugins::ConsentAsk>,
    /// A powerful capability's first-use question, while its red dialog is up.
    #[cfg(feature = "plugins")]
    pub plugin_powerful: Option<crate::state::plugins::PowerfulAsk>,
    /// A plugin's sign-in through a service's own server, while its dialog
    /// waits for the token to be pasted or to come back by a link.
    #[cfg(feature = "plugins")]
    pub plugin_sign_in: Option<crate::state::plugins::SignInAsk>,
    /// The plugin that last sent as an agent, without a keystroke, and when:
    /// the window shows that it is doing so while it is recent.
    #[cfg(feature = "plugins")]
    pub plugin_agent: Option<crate::state::plugins::AgentShown>,
    /// The activity a plugin shows on the account, and which plugin.
    #[cfg(feature = "plugins")]
    pub plugin_activity: Option<crate::state::plugins::ActivityShown>,
    /// The last warning that a plugin came close to Discord's rate limits,
    /// reached them or went over, until the person closes it.
    #[cfg(feature = "plugins")]
    pub plugin_rate_warning: Option<crate::state::plugins::RateShown>,
    /// The last run didn't close properly while plugins were on: what the
    /// window asks about it, until the person answers.
    #[cfg(feature = "plugins")]
    pub plugin_crash: Option<icebreak_plugins_store::safe_mode::Crash>,
    /// How kept deleted rows are drawn, as the retaining plugin chose.
    #[cfg(feature = "plugins")]
    pub retained_look: crate::plugins::retention::Look,
    /// When each kept deleted row was seen to go, in Unix milliseconds.
    #[cfg(feature = "plugins")]
    pub retained_at: std::collections::HashMap<String, u64>,
    /// What each plugin's overlay shows over the window, by plugin id, and
    /// whose name it is. Nothing while no plugin draws one.
    #[cfg(feature = "plugins")]
    pub plugin_overlays:
        std::collections::BTreeMap<String, Arc<icebreak_plugin_api::call::OverlaySet>>,
    /// What paces the overlays: the window hands it a frame for each plugin
    /// that asked for them.
    #[cfg(feature = "plugins")]
    pub plugin_overlay_ticker: Option<icebreak_plugins::bridge::OverlayTicker>,
    /// The plugin recording the microphone, which a red bar the plugin can't
    /// hide names for as long as it does, with Stop.
    #[cfg(feature = "plugins")]
    pub plugin_recording: Option<crate::state::plugins::RecordingShown>,
    /// The link the leaving dialog is about while plugins are asked, and what
    /// they offered to open it in.
    #[cfg(feature = "plugins")]
    pub plugin_link: Option<crate::state::plugins::LinkAsk>,
    /// The quick switcher's places in a plugin's order, for the search it was
    /// asked about.
    #[cfg(feature = "plugins")]
    pub plugin_switcher: Option<crate::state::plugins::SwitcherRanking>,
    /// The words a plugin adds after the window's title.
    #[cfg(feature = "plugins")]
    pub plugin_title: Option<crate::state::plugins::TitleShown>,
    /// The plugin whose sound is playing, for the line that says so.
    #[cfg(feature = "plugins")]
    pub plugin_playing: Option<crate::state::plugins::PlayingShown>,
    /// The messages a plugin sent, by item, with the plugin's name: each says
    /// so under it.
    #[cfg(feature = "plugins")]
    pub plugin_sent_by: HashMap<String, String>,
    /// The rooms whose calls plugins keep quiet on this device
    /// (`voice.ignore_call`): no ring, no notification, the call still shown.
    #[cfg(feature = "plugins")]
    pub plugin_quiet_calls: std::collections::BTreeSet<String>,
    pub switch_voice: Option<String>,
    /// A stream to watch once its call connects and they show sharing in
    /// it, as clicking them in the channel list asks: the voice channel and
    /// their user id. Discord drops a watch made before.
    pub pending_watch: Option<(String, String)>,
    /// A video call's room: the camera goes on once its call connects.
    pub pending_camera: Option<String>,
    /// The places visited before this one, newest last, and those stepped
    /// back from, for the title bar's back and forward arrows.
    pub nav_back: Vec<HistoryPlace>,
    pub nav_forward: Vec<HistoryPlace>,
    /// A step through that history is under way: it records no visit.
    pub nav_walking: bool,
    pub account: Option<String>,
    /// The account's name, avatar address and connection status, where the
    /// network gives them; a Discord-only build shows Discord's.
    pub account_name: Option<String>,
    /// The account's Discord username, shown in place of its status while
    /// the pointer is on the account card.
    pub account_username: Option<String>,
    /// Whether a Discord username change request is in flight.
    pub username_saving: bool,
    /// Error from the last Discord username change attempt, if any.
    pub username_error: Option<String>,
    pub account_avatar: Option<String>,
    /// The decoration around the account's avatar and its nameplate, which
    /// the account card at the bottom of the sidebar shows; Discord's.
    pub account_decoration: Option<Arc<str>>,
    /// The profile effects fetched lately, oldest first, which the profiles
    /// shown name.
    pub profile_effects: Vec<Arc<icebreak_model::chat::ProfileEffect>>,
    pub account_nameplate: Option<icebreak_model::chat::Nameplate>,
    /// The account's own Discord profile, for its card's banner, theme, name
    /// and badges, once its card asked for it.
    pub account_profile: Option<Arc<Profile>>,
    pub account_status: Option<String>,
    pub preview: bool,
    pub busy: bool,
    pub trusted: bool,
    pub online: bool,
    pub storage: Option<&'static str>,
    pub notice: Option<String>,
    /// Shared with the networks' lists they're shown from.
    pub rooms: Vec<Arc<ChatRoom>>,
    pub servers: Vec<Arc<ChatServer>>,
    /// What the card of a server's emoji shows of it beyond its name and icon,
    /// by server id, once Discord answered for it: how many of its members are
    /// online, and whether Discover lists it.
    pub server_previews: HashMap<String, ServerPreview>,
    /// What Discord last answered for a server tag's card, by the id of the
    /// server it asked about; the card shows it while it's for its server.
    pub tag_server: Option<(String, TagServerAnswer)>,
    /// Who else is typing, by room.
    pub typing: HashMap<String, Vec<String>>,
    /// The DMs and group DMs someone else is typing in, whose rows in the
    /// DM list show typing dots in place of the status dot, as Discord's.
    /// Kept as each typing change comes, so a row looks itself up once. A
    /// Discord DM's stays as other rooms open, since Discord says who types
    /// in every channel; a Matrix one's goes, as Matrix says it only for
    /// the open room.
    pub typing_dms: std::collections::BTreeSet<String>,
    /// When this account may send again in a room whose slowmode it waits
    /// out, in Unix milliseconds: its slowmode after a message of its own
    /// went, as Discord's client guesses it.
    pub slowmode_until: HashMap<String, u64>,
    /// How many sends a slowmode's wait has held back, for the window to
    /// flash the strip's countdown, as Discord's does.
    pub slowmode_held: u64,
    /// The `@` or `#` word being typed in the composer, if any: its sigil and
    /// what follows it.
    pub mention_query: Option<(char, String)>,
    /// What the selected room's messages may mention besides people: Discord's
    /// roles, @everyone and @here, and its server's channels.
    pub mention_groups: Vec<MentionGroup>,
    /// Members of the selected room a search found for mentioning, beyond those
    /// listed.
    pub found_members: Vec<ChatMember>,
    /// Server icons and avatars that arrived, by address; those off screen
    /// go once many have.
    pub pictures: HashMap<String, Arc<Picture>>,
    /// Counts pictures arriving and going, so a client can tell when its own
    /// copies of them are out of date.
    pub picture_changes: u64,
    /// Counts changes to Discord servers' categories, and to the roles that
    /// decide who sees them, so a client can tell when
    /// [`Application::categories`] may list others.
    pub category_changes: u64,
    /// Counts changes to [`Self::rooms`] and [`Self::servers`], so a client
    /// can tell when its own copies of them are out of date. Whatever
    /// changes either counts it.
    pub list_changes: u64,
    /// The channel categories folded shut in the window's channel list, by
    /// room id, as the window reports them ([`Action::FoldedCategories`]):
    /// what plugins read as a room's `collapsed`.
    pub folded_categories: std::collections::BTreeSet<String>,
    /// The rail's folders open in the window, by folder id, as the window
    /// reports them ([`Action::OpenFolders`]): what plugins read as a
    /// folder's `open` and hear as `folder_toggle`.
    pub open_folders: std::collections::BTreeSet<String>,
    /// The person's theme's colours by token, `0xaarrggbb`, as the window
    /// reports them ([`Action::ThemeColours`]) without any plugin's over
    /// them: what `ui.colors` answers.
    pub theme_colours: Vec<(String, u32)>,
    /// Typing is in the composer of the room in split view, as the window
    /// reports it ([`Action::BesideFocus`]): what `beside_focus` tells.
    pub beside_focus: bool,
    /// The panes the theme keeps from folding, each with why, as the window
    /// reports them ([`Action::FixedPanes`]): what `ui.fold_panes` refuses.
    pub fixed_panes: Vec<(String, String)>,
    /// What the window last said of the person's absence
    /// ([`Action::Inactive`]): since when nobody has used Icebreak, or `None`
    /// for someone using it, and whether idle may show.
    pub away_told: Option<(Option<u64>, bool)>,
    /// Since when Discord was told nobody is using Icebreak, as the plugins'
    /// `presence.idle_options` left it: `stay` keeps it past the window's
    /// return until `presence.wake`.
    pub away_since: Option<u64>,
    /// Counts changes to the people lists: [`Self::friends`],
    /// [`Self::friend_requests`], [`Self::discord_friends`],
    /// [`Self::discord_blocked`] and [`Self::pinned`], so a client can
    /// tell when what it made from them is out of date without comparing
    /// them.
    pub people_changes: u64,
    pub navigation: Navigation,
    pub channel_favorites: Arc<[ChannelFavorite]>,
    pub favorites_visible: bool,
    /// Favorites muted as a whole: their tile shows mentions but no unread mark.
    pub favorites_muted: bool,
    pub selected: Option<String>,
    /// The selected voice channel shows its chat in place of its call.
    pub voice_chat: bool,
    /// A Discord thread shown beside the selected channel.
    pub aside: Option<aside::Aside>,
    pub room_ready: bool,
    pub messages: Arc<Vec<Arc<ChatMessage>>>,
    /// The selected room's joined members, by role and then name; `None` while loading.
    /// Shared, so a channel's kept view holds the same list, and a list that
    /// came anew is one the UI can tell from the one it showed.
    pub members: Option<Result<Arc<Vec<ChatMember>>, &'static str>>,
    /// Where `members` fall in a Discord server channel's list, sized to
    /// its full count, as Discord's client shows it; `None` for a list
    /// shown as it is.
    pub member_rows: Option<Arc<MemberRows>>,
    /// A page of earlier history is on its way.
    pub loading_history: bool,
    /// The selected room's first message is loaded, so there's no earlier
    /// history to load.
    pub history_start: bool,
    /// Loading earlier history failed. It loads again only when asked
    /// with [`Action::Earlier`], rather than as the timeline scrolls.
    pub history_failed: bool,
    /// The timeline is a window of older messages, such as those around one
    /// jumped to, that doesn't reach the newest: live messages don't go in
    /// it, and the room counts them as unread. Newer pages load as it
    /// scrolls to its end, and [`Action::JumpToPresent`] leaves it.
    pub detached: bool,
    /// A page of newer messages, after the window, is on its way.
    pub loading_later: bool,
    /// Loading newer messages failed. They load again only when asked with
    /// [`Action::Later`], rather than as the timeline scrolls.
    pub later_failed: bool,
    /// The message the timeline should bring into view and highlight, and a
    /// count that changes with each jump, even to the same message.
    pub jump: Option<(String, u64)>,
    /// The selected room's first unread message as it was on opening the
    /// room, which the timeline draws the "New" divider above. It stays put
    /// while the room is open, as newer messages are read as they come.
    pub first_unread: Option<String>,
    /// The selected room's message that its new ones follow, as
    /// [`first_new`] takes it: the last read on opening the room, or
    /// once its timeline came without that one, the newest it had. A reply
    /// to this account's message is highlighted only while it's new.
    pub seen: Option<String>,
    /// Changes each time the timeline should bring [`Self::first_unread`]
    /// to its top: once when it's found, and on [`Action::JumpToUnread`].
    pub unread_jump: u64,
    /// The newest message of the selected room is in view, with the window
    /// in front, as [`Action::Reading`] says; a Discord channel is read only
    /// then, as Discord's client reads it.
    pub reading: bool,
    /// The newest message was read since the "New" divider was placed, so
    /// the bar that jumps back to it is gone.
    pub caught_up: bool,
    pub sending: Option<String>,
    /// The selected room's message the user is asked to confirm deleting.
    pub confirm_delete: Option<String>,
    /// The message whose poll the user is asked to confirm closing now.
    pub confirm_end_poll: Option<String>,
    /// The poll being made, while its dialog is open.
    pub poll_draft: Option<PollDraft>,
    /// A message being forwarded, while its dialog is open.
    pub forwarding: Option<Forwarding>,
    pub places_used: PlacesUsed,
    /// The Discord account's favourite emoji and the emoji it uses, which the
    /// emoji picker shows first.
    pub discord_emojis: DiscordEmojiLists,
    /// What the quick switcher searches for, while it's open.
    pub switcher: Option<String>,
    pub new_dm: Option<NewDm>,
    /// The selected DM's pinned messages, a search of it, and adding friends
    /// to it, each while it's open.
    pub pins: Option<Pins>,
    /// The room peeked at, and its newest messages once they came, while
    /// the peek shows.
    pub peek: Option<Peek>,
    /// The inbox's Unreads tab's messages while it shows, by room: `None`
    /// while asked for, then the page or why it didn't come.
    pub unreads: HashMap<String, Option<Result<UnreadPage, String>>>,
    pub search: Option<Search>,
    /// This account's recent Discord mentions, each with its room, the
    /// newest first, as its Mentions inbox lists them; see
    /// [`RoomCommand::RecentMentions`]. Each answer makes a new list, so
    /// a view can tell it changed by its pointer.
    pub recent_mentions: Arc<Vec<(String, Arc<ChatMessage>)>>,
    /// What they were last asked for, whose answer the list holds or will.
    pub recent_mentions_query: Option<icebreak_model::chat::MentionsQuery>,
    /// The open Discord channel's list of its threads.
    pub threads: Option<ThreadList>,
    /// The Discord forum on screen.
    pub forum: Option<ForumView>,
    /// The "New Thread" form beside the open Discord channel.
    pub new_thread: Option<NewThread>,
    /// The form for a post in a Discord forum, kept while other rooms show.
    pub new_post: Option<NewPost>,
    /// The reaction the pointer stayed over, by item and key, who the
    /// latest reactions hovered were, and the Reactions window.
    pub hovered_reaction: Option<(String, String)>,
    pub reaction_tips: Vec<ReactionTip>,
    pub reactions: Option<ReactionsWindow>,
    /// The GIF picker, and the account's favourite GIFs once fetched,
    /// counting each change for the stars on messages' GIFs.
    pub gifs: GifPicker,
    pub favorite_gifs: Option<Vec<FavoriteGif>>,
    pub favorite_gifs_changed: u32,
    /// The sticker picker, and Discord's default packs once they came.
    pub stickers: StickerPicker,
    pub add_people: Option<AddPeople>,
    pub group_edit: Option<GroupEdit>,
    /// Resolved inline invite cards for invite links seen in messages (bounded).
    pub inline_invites: HashMap<String, InlineInvite>,
    /// The selected Discord channel's topic, once the backend has said it.
    pub topic: Option<Arc<Topic>>,
    /// The image viewer, open over the selected room.
    pub viewer: Option<Viewer>,
    /// The video playing in the selected room.
    pub video: Option<Video>,
    /// The voice message playing, or paused, in the selected room.
    pub voice_message: Option<VoicePlayback>,
    /// Active voice message being recorded in the composer.
    pub voice_recording: Option<VoiceRecording>,
    /// How fast and loud voice messages play, until Icebreak closes.
    pub voice_tuning: VoiceTuning,
    /// The profile card that's open, shared as [`Self::panel_profile`] is.
    pub profile: Option<Arc<ProfileView>>,
    pub role: Option<RoleView>,
    /// Changes when selecting a room, including selecting the same room to retry opening it.
    pub selection_version: u64,
    /// Changes after logout so adapters can clear their inputs and focus sign-in.
    pub reset_version: u64,
    pub drafts: HashMap<String, String>,
    pub compose: HashMap<String, Compose>,
    pub edit: Option<Editing>,
    /// Files waiting in each room's composer for the next message.
    pub staged: HashMap<String, Vec<Staged>>,
    /// What plugins draw in the interface's slots; `None` with no plugin
    /// enabled.
    #[cfg(feature = "plugins")]
    pub plugin_slots: Option<Box<icebreak_plugins_ui::slots::Slots>>,
}
