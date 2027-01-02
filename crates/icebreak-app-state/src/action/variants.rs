//! Every `Action` the window can ask for.

use crate::state::prelude::*;

/// Somewhere a click would go; see [`Action::Prefetch`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ahead {
    Room(String),
    /// The conversation a server or the DMs open on.
    Place(Navigation),
    /// The viewer, on the image attachment at `index` of a message.
    Image {
        item: String,
        index: usize,
    },
}

pub enum Action {
    /// Selects, modals, app commands, discovery, connected apps and
    /// onboarding.
    Overlay(OverlayAction),
    /// Reactions, GIFs, stickers, threads and forum posts.
    Picker(PickerAction),
    /// Search, group chats, channels, invites, servers, links, leaving and
    /// the profile editor.
    Place(PlaceAction),
    /// Server settings, sign-in checks, person dialogs and Discord accounts.
    Settings(SettingsAction),
    /// The dialog that reports a message.
    Report(ReportAction),
    /// Reading a message aloud.
    Speech(SpeechAction),
    /// The rows of a Discord server channel's member list in view, `first`
    /// to `last` of [`AppState::member_rows`], which Discord sends.
    MemberRowsInView {
        first: usize,
        last: usize,
    },
    SelectRoom(String),
    /// Mark a listed conversation read, or every conversation of a listed
    /// server, as their menus do.
    MarkRead(String),
    /// Go to wherever a conversation is listed and open it.
    Open(String),
    /// [`Action::Open`], showing the conversation's messages: a voice
    /// channel's chat rather than its call, as a notification from it does.
    OpenChat(String),
    /// Show the selected voice channel's chat, or with `false` its call.
    ShowVoiceChat(bool),
    /// Go to the call this account is in, from the voice panel's link to it:
    /// its server and channel, or its DM; nothing while it already shows.
    GoToCall,
    /// Show a Discord thread beside the open channel, as its link in a
    /// message does; anything else opens as [`Action::Open`] does.
    OpenAside(String),
    CloseAside,
    /// Show the thread beside the open channel in place of it.
    ExpandAside,
    /// Load the thread beside's earlier messages.
    AsideEarlier,
    SetAsideDraft(String),
    SendAside,
    /// Leave reply or edit mode in the thread beside.
    CancelAsideCompose,
    /// Add files to the thread beside's next message.
    StageAside(Vec<PathBuf>),
    /// Take the file at this index out of the thread beside's next message.
    UnstageAside(usize),
    /// Mark the file at this index of the thread beside's next message as a
    /// spoiler, or not.
    ToggleAsideSpoiler(usize),
    SetDraft(String),
    /// The `@` or `#` word being typed in the composer changed, or there's
    /// none now: its sigil and what follows it.
    MentionQuery(Option<(char, String)>),
    /// Open the dialog for starting a DM, look for people in it, start one, or close it.
    OpenNewDm,
    /// Edit this account's newest message that can be edited, as Up in an empty
    /// composer does.
    EditLast,
    NewDmQuery(String),
    StartDm(Contact),
    CloseNewDm,
    Send,
    Reply(String),
    /// Open this message of this account's for editing in place.
    Edit(String),
    /// The text of the open edit's field changed.
    SetEditText(String),
    /// Save the open edit; an empty one asks whether to delete the message.
    SaveEdit,
    /// Close the open edit, dropping what was typed in it.
    CancelEdit,
    CancelCompose,
    React {
        item: String,
        key: String,
    },
    RequestDelete(String),
    /// Delete a message without asking first, as Shift and a click on its
    /// Delete do in Discord's client.
    DeleteNow(String),
    /// Vote for these answers of a Discord message's poll, by item, in
    /// place of this account's vote; none takes it back.
    Vote {
        item: String,
        answers: Vec<u64>,
    },
    /// Open the "Create a Poll" dialog for the open Discord conversation.
    OpenPollDraft,
    EditPoll(PollEdit),
    PostPoll,
    ClosePollDraft,
    /// Ask to make sure before closing this account's poll, by item.
    AskEndPoll(String),
    CancelEndPoll,
    /// Close the poll asked about now.
    EndPoll,
    /// Open the Reactions window on who voted in a message's poll, by
    /// item: for one answer, or the first.
    ShowVoters {
        item: String,
        answer: Option<u64>,
    },
    /// Pin a message of the selected room to its pinned messages, or
    /// unpin it if it's there.
    PinMessage(String),
    /// Suppress all embeds on a Discord message for everyone in its channel.
    SuppressEmbeds(String),
    /// Mark a Discord message's channel unread from that message on, as
    /// Mark Unread in its menu, or Alt+Enter on it, does.
    MarkUnread(String),
    /// Open the forward dialog for a message of the selected room.
    StartForward(String),
    /// Choose a conversation to forward that message to, or leave it out.
    ChooseForward(String),
    /// Search the conversations it may go to.
    SearchForward(String),
    /// Forward it to those chosen, with this message added.
    Forward(String),
    CloseForward,
    /// Open the quick switcher, or close it if it's open.
    ToggleSwitcher,
    /// Search the places it goes to.
    SearchSwitcher(String),
    /// Go to a conversation or server it found, and close it.
    SwitchTo(String),
    CloseSwitcher,
    ConfirmDelete,
    CancelDelete,
    Retry(String),
    CancelSend(String),
    /// Add files to the selected room's next message.
    Stage(Vec<PathBuf>),
    /// Take the file at this index out of the next message.
    Unstage(usize),
    /// Mark the file at this index of the next message as a spoiler, or not.
    ToggleSpoiler(usize),
    /// Write the name or alt text of the file at `index` of a next message.
    EditStaged {
        within: crate::action::StagedIn,
        index: usize,
        edit: crate::action::StagedEdit,
    },
    /// Save the attachment at `index` of an item.
    SaveAttachment {
        item: String,
        index: usize,
        path: PathBuf,
    },
    /// Copy the picture of the attachment at `index` of an item.
    CopyAttachment {
        item: String,
        index: usize,
    },
    /// Show an item's image attachment large.
    ViewImage {
        item: String,
        index: usize,
    },
    /// Play an item's video attachment where it shows, at most `width` by
    /// `height` pixels.
    PlayVideo {
        item: String,
        index: usize,
        width: u32,
        height: u32,
    },
    /// Control the video playing.
    Video(icebreak_model::chat::VideoCommand),
    /// Play an item's voice message, or pause it while it plays.
    ToggleVoiceMessage(String),
    /// Start, cancel, or send a recorded Discord voice message in the open room.
    StartVoiceRecording,
    CancelVoiceRecording,
    SendVoiceRecording,
    /// Play voice messages at the next speed: 1, 1.5, then 2 times as fast.
    CycleVoiceMessageSpeed,
    /// Play voice messages this loud, from 0 to 1 as the slider stands,
    /// unmuting them; 0 mutes them.
    VoiceMessageVolume(f32),
    /// Mute voice messages, or unmute them at the volume they had.
    MuteVoiceMessages(bool),
    /// Move an item's voice message this far through it, from 0 to 1.
    MoveVoiceMessage(String, f32),
    /// Show the message's next image, or with -1 its previous one, wrapping around.
    StepImage(isize),
    CloseImage,
    DismissNotice,
    /// Load the page of history before the selected room's oldest loaded
    /// message, as the timeline does when scrolled near its top, unless one
    /// is on its way or the first message is loaded.
    Earlier,
    /// Show the selected room's message with this item; see
    /// [`AppState::jump`]. When the timeline doesn't have it, the messages
    /// around it load in its place; see [`AppState::detached`].
    Jump(String),
    /// Open a room, unless it's open, and show its message with this item,
    /// as [`Action::Jump`] does.
    JumpInRoom {
        room: String,
        item: String,
    },
    /// Show the selected room's first unread message; see
    /// [`AppState::first_unread`].
    JumpToUnread,
    /// Whether the newest message of the selected room is in view, with the
    /// window in front and no jump settling; see [`AppState::reading`].
    Reading(bool),
    /// Load the page after the newest message of a window of older ones,
    /// as the timeline does when scrolled near its end, unless one is on
    /// its way.
    Later,
    /// Show the selected room's newest messages again in place of a window
    /// of older ones.
    JumpToPresent,
    /// Download pictures that show outside the state, such as the emoji
    /// picker's; see [`MediaCommand::Pictures`].
    LoadPictures(Vec<String>),
    /// Images requested by Discovery that no visible view needs anymore.
    ReleasePictures(Vec<String>),
    /// The window is away. Offscreen previews may be decoded again.
    ReleasePreviews,
    /// Memory is short: let go of the decoded pictures nothing shows, but
    /// these, which the window's view still holds.
    TrimPictures(Vec<String>),
    /// Memory is no longer short: hold the pickers' pictures let go of
    /// again, before a picker opens on them.
    HoldPictures,
    /// Download pictures the emoji picker shows or is about to, nearest
    /// first, ahead of those it asked for before: one already on its way moves
    /// up rather than going twice. Nothing on screen changes until they come.
    LoadPicturesFirst(Vec<String>),
    /// The enlarged avatar in the image viewer is gone.
    ReleaseAvatarPicture(String),
    /// The emoji picker closed: lets go of the custom emoji pictures in memory
    /// but those the messages on screen show, since the disk cache holds them
    /// and the next look reads them again.
    UnloadEmojiPictures,
    /// The emoji picker scrolled on: lets go of the custom emoji pictures
    /// but these, which are near what it shows, and those shown elsewhere.
    KeepEmojiPictures(Vec<String>),
    /// The emoji picker opened: every custom emoji's picture not yet in the
    /// disk cache is fetched to it, once a session, after whatever shows.
    CacheEmojiPictures,
    /// Offer this network's sign-in, to add an account of it: on the
    /// sign-in screen, or beside the accounts signed in.
    AddAccount(Network),
    /// Sign in with these answers to the network's sign-in flow: a form's
    /// fields, a pasted token, or the button that asks for a QR code. With
    /// no keyring running on Linux, they go again with
    /// [`icebreak_protocol::backend::IN_FILE`].
    SignInAnswer(icebreak_protocol::backend::SignInAnswers),
    /// Stop the sign-in under way.
    CancelSignIn,
    /// Make this account of the network, by id, the active one.
    SwitchAccount(Network, String),
    /// Forget this account of the network on this device, by id, or the
    /// active one with none.
    RemoveAccount(Network, Option<String>),
    Restore,
    Recover(String),
    RefreshTrust,
    RetrySync,
    Logout,
    Preview,
    RequestJoinVoice(String),
    /// Join a room's call with the camera on, as Discord's video call button does.
    StartVideoCall(String),
    /// Go back to the conversation visited before this one, as Discord's
    /// title bar arrow and Alt+Left do.
    NavigateBack,
    /// Go forward again after going back.
    NavigateForward,
    LoadCallRegions,
    SetCallRegion {
        room: String,
        region: String,
    },
    /// Answer a Discord DM call ringing this account: join it, leaving any
    /// other call, without opening the conversation; or decline it.
    AcceptCall(String),
    DeclineCall(String),
    /// Send a Discord user a friend request, or accept theirs.
    Befriend(String),
    /// Open the DM with someone, by Discord user id or Matrix ID, starting
    /// one with a Discord friend or a Matrix user if there's none.
    MessagePerson(String),
    /// Send someone a message from their profile card, in their DM, which
    /// opens, or starts as [`Action::MessagePerson`] starts one.
    MessageFromProfile {
        user: String,
        text: String,
    },
    /// Answer a conversation from its notification, without opening it: the
    /// message is sent and the conversation read.
    AnswerNotified {
        room: String,
        text: String,
    },
    /// Show or hide the other person's profile beside a one-to-one DM.
    ShowProfilePanel(bool),
    /// Ignore a Discord user's friend request, or cancel this account's.
    RemoveFriendRequest(String),
    /// Pin a DM to the top of the DM list, or unpin it.
    Pin {
        room: String,
        pinned: bool,
    },
    /// The DMs pinned on this device, as it remembers them.
    SetPinned(Vec<String>),
    /// Close a Discord DM; it comes back when either side writes.
    CloseDm(String),
    /// Show the selected DM's pinned messages, or stop.
    ShowPins(bool),
    /// Peek at a room's newest messages without opening or reading it, as
    /// holding Alt over it in the channel list asks, or stop.
    Peek(Option<String>),
    /// The pointer rests on a place in the lists or an image, or presses it
    /// (`sure`): have what it opens ready for the click.
    Prefetch {
        place: Ahead,
        sure: bool,
    },
    /// The conversations the sidebar shows, in its order: have those
    /// likeliest to open next ready.
    RoomsInView(Vec<std::sync::Arc<ChatRoom>>),
    /// Show the conversation on its way without waiting for its messages:
    /// what's typed next is for it.
    ShowOpening,
    /// Asks for these rooms' unread messages for the inbox's Unreads tab,
    /// those not asked for already, without opening or reading them.
    LoadUnreads(Vec<String>),
    /// The Unreads tab closed: its messages go.
    ForgetUnreads,
    /// Undoes the inbox's Mark As Read of a Discord room: unread again
    /// after `last_read`, with `mentions` of those calling on this account,
    /// as Ctrl+Z in Discord's Unreads tab does.
    UndoMarkRead {
        room: String,
        last_read: String,
        mentions: u64,
    },
    /// Asks for this account's recent Discord mentions, as its Mentions
    /// inbox lists them under its filter.
    LoadRecentMentions(icebreak_model::chat::MentionsQuery),
    /// Discord's For Later: bookmarks and reminders.
    Saved(super::SavedAction),
    /// Pictures the picker draws that are not on screen, by address, which it
    /// shows once they come.
    WantedPictures(Vec<String>),
    /// Set the Discord status: `online`, `idle`, `dnd` or `invisible`.
    SetStatus(AccountPresence),
    /// Drops a Discord server or folder in the rail.
    FileServer {
        server: String,
        target: String,
        before: Option<bool>,
    },
    /// Share the game the Discord account plays, or stop.
    ShowGame(bool),
    /// Set how loud the Discord account's soundboard plays, on its slider
    /// from 0 to 100.
    SoundboardVolume(f32),
    /// List the sounds the Discord account may join calls with.
    LoadSoundCatalog,
    /// Set the Discord account's join sound for `server`, or for every
    /// server, to the sound with this id, or take it away.
    SetJoinSound {
        server: Option<String>,
        sound: Option<String>,
    },
    /// The channel categories the window's list has folded shut, by room id,
    /// every one of them: told at start and whenever one is toggled, so
    /// plugins read the folds as a room's `collapsed`.
    FoldedCategories(Vec<String>),
    /// The rail's folders the window has open, by folder id, every one of
    /// them: told at start and whenever one is toggled, so plugins read a
    /// folder's `open` and hear `folder_toggle`.
    OpenFolders(Vec<String>),
    /// The person's theme's colours by token, `0xaarrggbb`, as the window
    /// shows them before any plugin's: told whenever the theme changes, so
    /// `ui.colors` answers from them.
    ThemeColours(Vec<(String, u32)>),
    /// Typing moved into the composer of the room in split view (`true`)
    /// or out of it, as the window saw it: plugins hear `beside_focus`.
    BesideFocus(bool),
    /// A pane a plugin folds unrolled, folded, was pinned or unpinned in
    /// the window: plugins hear `pane_fold`.
    PaneFolded {
        pane: String,
        open: bool,
        pinned: bool,
    },
    /// The panes the theme keeps from folding (`sidebar`, `members`), each
    /// with why, as the window reads its layout.
    FixedPanes(Vec<(String, String)>),
    /// Nobody has used Icebreak since then, in Unix milliseconds, or someone is
    /// using it again; and whether that may show Discord idle.
    Inactive {
        since: Option<u64>,
        show_idle: bool,
    },
    ConfirmVoiceSwitch,
    CancelVoiceSwitch,
    /// Someone in a voice channel was clicked in the channel list, by
    /// user id: watch their stream, joining the call first, which asks if
    /// it isn't joined yet; or, with only a camera on, show the call.
    ShowVoicePerson {
        room: String,
        user: String,
    },
    DismissVoiceError,
    /// Close the dialog saying Discord stopped reconnecting, which leaves
    /// its banner.
    DismissDiscordStopped,
    Voice(icebreak_model::voice::Command),
    /// Watch someone's stream beside those watched already, by their id,
    /// as Shift and a click on their tile, or its Start watching multiple
    /// streams, do in Discord's client. `Voice(Command::Watch)` watches it
    /// in place of the one watched, as a plain click does.
    WatchAlongside(String),
    /// Turn the microphone on as a call connects, as a preference asks; quietly,
    /// since joining already made a sound.
    UnmuteOnJoin,
    /// Deafen as a call connects, as a preference asks; quietly too.
    /// `unmuted` is the preference to join unmuted, which undeafening
    /// then follows.
    DeafenOnJoin {
        unmuted: bool,
    },
    /// List Discord channels this account can't see, locked.
    ShowHiddenChannels(bool),
    /// Whether new replies notify the person they reply to.
    ReplyPing(bool),
    /// Switch whether the reply being written notifies its author: in the
    /// thread beside's composer, or the selected room's.
    ToggleReplyPing {
        aside: bool,
    },
    /// Take tracking parameters out of links in sent messages.
    StripTracking(bool),
    /// Turns nameplates off, or on again.
    HideNameplates(bool),
    /// Leave out messages from people this account blocked, rather than
    /// collapsing them.
    HideBlocked(bool),
    /// Whether a call from someone's menu starts without asking first.
    SkipCallPrompt(bool),
    /// The window gained or lost focus.
    WindowFocused(bool),
    /// Hides or shows the cards in the member list's Activity panel.
    ActivityCardsHidden(bool),
    /// A tab of the full profile opened.
    OpenProfileTab(ProfileTab),
    /// One of someone's Rich Presence buttons clicked: its address opens
    /// after the question a link to outside asks. As Discord's client finds
    /// it: in the presence's own metadata, else in what Discord gave for the
    /// person's activity, else asked of Discord.
    OpenActivityButton(ActivityButtonPress),
    /// The account's card opened: ask for its own profile, which it draws from.
    LoadOwnProfile,
    /// Pick the server whose tag to wear in the profile editor; empty for none.
    ChooseServerTag(String),
    /// Set the name style from its window; colours are hex, joined by commas.
    ChooseNameStyle {
        font: u8,
        effect: u8,
        colours: String,
    },
    /// The profile editor's wishlist tab opened.
    OpenWishlist,
    /// Which cosmetics show, from Settings → Appearance → Profiles. What's
    /// shown loses what's turned off at once; what's turned on shows as its
    /// pictures arrive, and a profile's effect once the profile is fetched
    /// again.
    SetCosmetics(Cosmetics),
    /// Mark Discord channels read on Discord when reading them in Icebreak.
    SyncDiscordReads(bool),
    /// Accept a Discord message request, by its conversation, or ignore it.
    AnswerRequest {
        room: String,
        accept: bool,
    },
    /// Show the profile of a member of the selected room, as a card beside
    /// the member list or large.
    ShowProfile {
        user: String,
        large: bool,
    },
    /// Ask Discord what a server's card shows, for the card an emoji of it
    /// opens: how many of its members are online, and whether Discover lists
    /// it. Nothing is asked twice for the same server.
    PreviewServer(String),
    /// A server tag's card opened, by the id of the server the tag is from:
    /// ask Discord for the server's profile, which it gives again from what
    /// it fetched in the last few minutes.
    OpenServerTag(String),
    /// Show the profile of the other person in a one-to-one DM, large.
    ShowDmProfile(String),
    /// Show the profile of a friend a profile lists as mutual, by Discord
    /// user id: as a card, or large.
    ShowFriendProfile {
        user: String,
        large: bool,
    },
    /// Show the open profile card large.
    EnlargeProfile,
    CloseProfile,
    /// Show the members of a role mentioned in a message, or stop.
    ShowRole(String),
    CloseRole,
    /// Something asked of the plugin system; see [`state::plugins::Action`].
    #[cfg(feature = "plugins")]
    Plugin(crate::state::plugins::Action),
    /// Something asked of Settings → Plugins; see [`state::plugins::page::Request`].
    #[cfg(feature = "plugins")]
    PluginsPage(icebreak_plugins_ui::page::Request),
}
