//! Every `Action` the window can ask for.

use crate::state::prelude::*;
pub enum Action {
    /// The rows of a Discord server channel's member list in view, `first`
    /// to `last` of [`AppState::member_rows`], which Discord sends.
    MemberRowsInView {
        first: usize,
        last: usize,
    },
    UseButton {
        item: String,
        custom_id: String,
    },
    OpenSelect {
        item: String,
        custom_id: String,
    },
    OpenModalSelect(usize),
    ToggleSelect(usize),
    SearchSelect(String),
    SubmitSelect,
    /// Closes the open menu: a menu of several options sends what changed,
    /// as Discord's does when its dropdown closes.
    CloseSelect,
    /// The form's field at `index` takes `value`: a text input's text, the
    /// option a radio group picks, the option a checkbox group checks or
    /// unchecks; a checkbox is checked or unchecked whatever it is.
    SetModalField {
        index: usize,
        value: String,
    },
    /// Files for the form's file upload at `index`, after those it has.
    AddModalFiles {
        index: usize,
        files: Vec<PathBuf>,
    },
    /// The form's file upload at `index` leaves out its `file`th file.
    RemoveModalFile {
        index: usize,
        file: usize,
    },
    SubmitModal,
    CloseModal,
    /// The draft is `/` and what follows it, to find an app command by.
    /// See application/slash.rs.
    SlashQuery(String),
    /// One of the commands the picker offers, by its place.
    PickCommand(usize),
    /// What the person entered for an option of the command being written.
    SetCommandOption {
        index: usize,
        value: String,
    },
    /// Runs the command `command` (its id in the index), on `target`, the
    /// message item or user a context-menu command acts on, or as written
    /// in the composer with none.
    RunAppCommand {
        command: String,
        target: Option<String>,
    },
    /// A message's or a person's menu opened: asks for the open room's
    /// command index, unless it's kept, for the menu's "Apps".
    AskAppCommands,
    /// The composer writes this option of the command, as Tab or a click on
    /// its pill moves to it.
    FocusCommandOption(usize),
    /// Escape closes the list over the composer, then the command being
    /// written; with `true`, Backspace in an empty first option puts the
    /// command's name back to pick another.
    CloseCommand(bool),
    /// Hides an ephemeral message, the item, as Discord's "Dismiss message"
    /// does: only here, with no request. Phase 1d; application/ephemeral.rs.
    DismissEphemeral(String),
    Navigate(Navigation),
    FavoriteChannel {
        room: String,
        favorite: bool,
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
    /// Items in or near the selected timeline's viewport, in timeline order,
    /// and whether it follows the newest message.
    VisibleMessages {
        room: String,
        items: Vec<String>,
        at_end: bool,
    },
    /// People in or near the open room's member list viewport, in the list's
    /// order: what a plugin that badges people is asked about, so a large
    /// server costs what its list shows.
    VisibleMembers {
        room: String,
        ids: Vec<String>,
    },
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
    /// picker's; see [`DiscordCommand::Pictures`].
    LoadPictures(Vec<String>),
    /// Images requested by Discovery that no visible view needs anymore.
    ReleasePictures(Vec<String>),
    /// The window is away. Offscreen previews may be decoded again.
    ReleasePreviews,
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
    Login {
        homeserver: String,
        username: String,
        password: String,
    },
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
    /// Show a screen of the DM list in place of the conversation.
    OpenDmScreen(DmScreen),
    /// Open Discord Server Discovery, filter by category or search query, load
    /// more results, or open/join a discovered server.
    OpenDiscover,
    DiscoverCategory(u32),
    DiscoverQuery(String),
    DiscoverSearch,
    DiscoverMore,
    OpenDiscoveredServer(String),
    /// Show Browse Channels for the Discord server navigated to in place
    /// of its conversation.
    BrowseChannels,
    /// Tick a channel's box in Browse Channels, by its room id, or a
    /// category's switch, or clear it with `follow` false.
    BrowseFollow {
        room: String,
        follow: bool,
    },
    /// List the accounts linked to the Discord account and the apps it
    /// authorized, as Settings' Connected Apps opens.
    LoadConnectedApps,
    /// Show a linked account on the profile, or what it does as the status,
    /// or not.
    SetLinkedAccount {
        kind: String,
        id: String,
        on_profile: Option<bool>,
        show_activity: Option<bool>,
    },
    /// Unlink an account.
    RemoveLinkedAccount {
        kind: String,
        id: String,
    },
    /// Link an account of the service `kind`, signing in to it in the
    /// browser.
    LinkAccount(String),
    /// Take back an app's authorization, by its id.
    Deauthorize(String),
    /// Open a server's onboarding prompts and/or membership verification form.
    OpenOnboarding {
        server: String,
        edit_prompts: bool,
    },
    /// Toggle an answer option in the open onboarding prompt.
    ToggleOnboardingOption {
        prompt: String,
        option: String,
    },
    /// Move to the next onboarding step, or submit on the final step.
    OnboardingNext,
    /// Move back to the previous onboarding question.
    OnboardingBack,
    /// Submit the onboarding answers and/or membership verification form.
    SubmitOnboarding,
    /// Close the onboarding screen for now, leaving the banner available.
    DismissOnboarding,
    /// Update a TERMS checkbox on the verification step.
    SetVerificationTerms {
        index: usize,
        agreed: bool,
    },
    /// Update a TEXT_INPUT or PARAGRAPH field on the verification step.
    SetVerificationText {
        index: usize,
        text: String,
    },
    /// Update a MULTIPLE_CHOICE field on the verification step.
    SetVerificationChoice {
        index: usize,
        choice: usize,
    },
    /// Open the DM with someone, by Discord user id or Matrix ID, starting
    /// one with a Discord friend or a Matrix user if there's none.
    MessagePerson(String),
    /// Send someone a message from their profile card, in their DM, which
    /// opens, or starts as [`Action::MessagePerson`] starts one.
    MessageFromProfile {
        user: String,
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
    /// The pointer went over a message's reaction, by item and key, or left
    /// it.
    HoverReaction(Option<(String, String)>),
    /// Open the GIF picker, or close it.
    OpenGifs,
    CloseGifs,
    /// The GIF picker's search field, after a pause in typing.
    SearchGifs(String),
    /// Show one of the GIF picker's views.
    ShowGifs(GifView),
    /// Search for a trending term from the GIF picker's home.
    SearchGifCategory(String),
    /// The pictures of the GIFs on screen or about to be, with the size to
    /// decode each at, and whether the list is scrolled near its end.
    GifsShown {
        shown: Vec<(String, u32, u32)>,
        near_end: bool,
    },
    /// Send a GIF, by its page, or with `insert` put it in the composer.
    PickGif {
        url: String,
        insert: bool,
    },
    /// Add a GIF to the favourites, by its page, or take it out.
    FavoriteGif(String),
    /// The same for a message's GIF, by item and attachment.
    FavoriteMessageGif {
        item: String,
        index: usize,
    },
    /// Load the favourite GIFs, if they haven't, as a star is about to be
    /// used.
    LoadFavoriteGifs,
    /// Open the sticker picker, or close it.
    OpenStickers,
    CloseStickers,
    /// The pictures of the picker's tiles in sight, by their addresses.
    StickersShown(Vec<String>),
    /// The sticker picker's search field: the stickers whose names hold it.
    SearchStickers(String),
    /// Send a sticker, by its id, as a message of its own.
    PickSticker(String),
    /// Star an emoji among the Discord account's favourites, or let it go, by
    /// the name Discord's settings keep it by: a custom emoji's id, or a
    /// Unicode emoji's Discord name.
    FavoriteEmoji(String),
    /// Pictures the picker draws that are not on screen, by address, which it
    /// shows once they come.
    WantedPictures(Vec<String>),
    /// Keep a sticker among the favorites, or let it go, by its id.
    FavoriteSticker(String),
    /// Open a message's Reactions window, by item, on the reaction `key`,
    /// or the one most reacted with.
    ShowReactions {
        item: String,
        key: Option<String>,
    },
    CloseReactions,
    /// Show who reacted with another of the window's reactions.
    ShowReactors(String),
    /// Load the window's next page of people.
    MoreReactors,
    /// Remove someone's reaction in the window, by user id: this
    /// account's, or as a moderator anyone's.
    RemoveReactor(String),
    /// Show the open Discord channel's list of its threads, or close it.
    ShowThreads(bool),
    /// Search the list's threads by name; an empty query shows the list.
    SearchThreads(String),
    /// Load the list's next page of archived threads.
    MoreThreads,
    /// Search the forum's posts by title; an empty query shows them all.
    SearchPosts(String),
    /// Toggle a tag filter on the forum on screen.
    ToggleForumTag(String),
    /// Clear all active tag filters on the forum on screen.
    ClearForumTags,
    /// Sort the forum on screen by when its posts were made (`true`) or by
    /// their latest message (`false`).
    SetForumSort(bool),
    /// Switch the forum on screen between gallery grid (`true`) and list (`false`).
    SetForumGallery(bool),
    /// The forum's list of posts scrolled near its end: load more of them.
    MorePosts,
    /// Open the form for a post in the forum on screen.
    NewPost,
    /// Write the form's title or message.
    WriteNewPost {
        title: Option<String>,
        body: Option<String>,
    },
    /// Give the post a tag, by id, or take it away.
    TogglePostTag(String),
    /// Make the post the form describes.
    CreatePost,
    /// Close the form, asking first if something was written; close it
    /// anyway; or go back to it.
    CloseNewPost,
    LeaveNewPost,
    StayInNewPost,
    /// Open the "New Thread" form beside the open channel: from a message,
    /// by item, or from none.
    NewThread {
        message: Option<String>,
        from: ThreadFrom,
    },
    /// Write the form's name or first message, or choose a private thread.
    WriteNewThread {
        name: Option<String>,
        body: Option<String>,
    },
    SetThreadPrivate(bool),
    /// Add files to the form's first message, take the one at this index
    /// out, or mark it as a spoiler or not.
    StageFirst(Vec<PathBuf>),
    UnstageFirst(usize),
    ToggleFirstSpoiler(usize),
    /// Start the thread the form describes.
    CreateThread,
    /// Close the form, asking first if something was written; close it
    /// anyway; or go back to it.
    CloseNewThread,
    LeaveNewThread,
    StayInNewThread,
    /// Search the selected DM's messages, or a server channel's server;
    /// an empty query ends the search.
    Search(String),
    /// Show this page of the search's results, from 0.
    SearchPage(u32),
    /// Search again in this order, from the first page.
    SearchSort(icebreak_model::chat::SearchSort),
    /// Show the results from people this account blocked or ignores, or
    /// hide them again.
    ShowHiddenResults(bool),
    /// Open the picker that adds friends to the selected DM, look among
    /// them, choose a friend or unchoose them, add those chosen, or close it.
    OpenAddPeople,
    AddPeopleQuery(String),
    ChoosePerson(String),
    AddPeople,
    CloseAddPeople,
    /// Open Edit Group for a Discord group DM, by room id, change its
    /// fields, or save. Closing it with changes unsaved asks first, then
    /// discards them or goes back to editing.
    OpenGroupEdit(String),
    GroupEditName(String),
    GroupEditIcon(Option<std::path::PathBuf>),
    SaveGroupEdit,
    CloseGroupEdit,
    DiscardGroupEdit,
    KeepEditingGroup,
    /// Mute a Discord DM, or unmute it.
    MuteDm {
        room: String,
        muting: icebreak_model::chat::Muting,
    },
    /// Change this account's notification settings for a Discord server, by
    /// its server id, or for a channel or category in it, by its room id.
    ChangeNotifications {
        place: String,
        change: icebreak_model::chat::NotificationChange,
    },
    /// Pin a Discord server's channel, by its room id, to the top of its
    /// channel list, or unpin it with `pinned` false.
    PinChannel {
        room: String,
        pinned: bool,
    },
    /// Move a Discord server's channel or category, by its room id, where
    /// dropping it in the channel list lands it; see
    /// [`Application::landing`].
    MoveChannel {
        room: String,
        landing: Landing,
    },
    /// Answer whether a channel dragged into a category takes its
    /// permissions: with `Some(sync)` it moves, and with none it stays.
    AnswerMoveSync(Option<bool>),
    /// Add a Discord server's channel or category, by its room id, to the
    /// channel list that shows only those this account follows, or remove
    /// it with `follow` false.
    FollowChannel {
        room: String,
        follow: bool,
    },
    /// Show every channel of a Discord server, by its server id, or with
    /// `show` false only those this account follows.
    ShowAllChannels {
        server: String,
        show: bool,
    },
    /// Join a Discord thread, by its room id, or leave it with `join` false,
    /// from the menu Discord's client names `location`.
    JoinThread {
        room: String,
        join: bool,
        location: &'static str,
    },
    /// Open the invite dialog of a Discord server, by its server id, or of
    /// a channel, by its room id, which makes a link at once; make another
    /// that lasts `max_age` seconds, 0 for good, and works `max_uses`
    /// times, 0 for any number; or close it.
    OpenInvite(String),
    MakeInvite {
        max_age: u32,
        max_uses: u32,
    },
    CloseInvite,
    /// Send a Discord user an invite to a server, by its server id, from
    /// their menu's Invite to server submenu.
    InviteToServer {
        user: String,
        server: String,
    },
    /// Open Join a Server; look up the invite in what was typed or pasted
    /// into it; open it for a clicked invite link, by its code; join by
    /// the invite it shows, or open the server for a member; open the
    /// captcha Discord asked for again; or close it.
    OpenJoinServer,
    /// Open Create a Server, edit its name/icon, create it, or close it.
    OpenCreateServer,
    CreateServerName(String),
    CreateServerIcon(Option<PathBuf>),
    CreateServer,
    CloseCreateServer,
    FindInvite(String),
    EditInvite(String),
    OpenInviteLink(String),
    /// Resolve a Discord invite code seen in a message for its inline card.
    ResolveInlineInvite(String),
    /// Click Join / Joined on an inline invite card in a message.
    AcceptInlineInvite(String),
    JoinServer,
    OpenJoinCaptcha,
    CloseJoin,
    /// Open a clicked authorization link, by its query; pick the
    /// server it installs to, by its Discord id; authorize it; or
    /// close its dialog.
    OpenOAuthLink(String),
    ChooseOAuthGuild(String),
    AuthorizeOAuth,
    CloseOAuth,
    /// Open a clicked scheduled-event link, by its server and event
    /// ids; mark this account interested in the event it shows, or no
    /// longer interested; or close its dialog.
    OpenEventLink {
        guild: String,
        event: String,
    },
    ToggleEventInterest,
    CloseEvent,
    /// Open a clicked gift link, by its code; redeem the gift it
    /// shows, when asked; open it in the browser, for a gift only Discord
    /// can redeem; or close its dialog.
    OpenGiftLink(String),
    RedeemGift,
    OpenGiftInBrowser,
    CloseGift,
    /// Open the dialog that makes a channel of this kind, from a Discord
    /// server's menu, by its server id, or one like a channel in its
    /// category, from the channel's menu, by its room id.
    NewChannel {
        place: String,
        kind: icebreak_model::chat::ChannelKind,
    },
    /// Open a Discord channel's or category's dialog from its menu, which
    /// copies or deletes it; carry it out with what was written, making one
    /// of `kind` where the dialog chooses; or close it.
    AskChannel(ChannelAsk),
    /// Open a Discord channel's or category's settings, by its room id;
    /// what they were given.
    OpenChannelSettings(String),
    ChannelSettings(ChannelInput),
    SaveChannel {
        kind: icebreak_model::chat::ChannelKind,
        settings: icebreak_model::chat::ChannelSettings,
    },
    SaveThreadTags(Vec<String>),
    CloseChannelDialog,
    /// Ask before leaving a Discord server, by its server id, or a group
    /// DM, by its room id; tick or untick leaving the group without telling
    /// its other members; leave the one asked about; or stay.
    AskLeaveServer(String),
    AskLeaveGroup(String),
    ToggleSilentLeave,
    Leave,
    CloseLeave,
    /// Open a Discord server's privacy settings dialog, save updated switches,
    /// or close it.
    OpenServerPrivacy(String),
    SetServerPrivacy(icebreak_model::chat::ServerPrivacy),
    CloseServerPrivacy,
    /// Open the editor of this account's main Discord profile, or of its
    /// profile in a Discord server, by its server id or one of its
    /// channels' room ids; change a text in it; read a picture chosen for
    /// its avatar or banner; go back to the fallback's; save what changed;
    /// open Discord's Nitro page, which some fields take; or close it.
    EditProfile,
    /// The same in Settings' Profiles, on its Main Profile tab: the page
    /// keeps what's written when a save has nothing to save.
    EditProfileInSettings,
    EditServerProfile(String),
    WriteProfile {
        field: ProfileText,
        text: String,
    },
    PickProfilePicture {
        kind: icebreak_protocol::chat::ProfilePicture,
        path: PathBuf,
    },
    ResetProfilePicture(icebreak_protocol::chat::ProfilePicture),
    /// Undo every change in the profile editor, as its bar's Reset does.
    UndoProfileEdits,
    SaveProfile,
    /// Change this account's Discord username, confirmed with its current password.
    ChangeUsername {
        username: String,
        password: String,
    },
    /// Clear any error shown from a previous username change attempt.
    ClearUsernameError,
    UnlockNitro,
    CloseProfileEditor,
    /// Open a Discord server's settings, by its server id or one of its
    /// channels' room ids; go to another page; change a text of the page,
    /// read a picture chosen for the server or remove one; undo or save
    /// what changed, as the bar's Reset and Save Changes do; or close
    /// them. Leaving a page with unsaved changes shakes the bar instead.
    OpenServerSettings(String),
    ServerSettingsSection(icebreak_protocol::chat::SettingsSection),
    WriteServerSetting {
        field: SettingsText,
        text: String,
    },
    ToggleServerSetting(SettingsToggle),
    ChooseServerSetting(SettingsChoice),
    PickServerPicture {
        kind: icebreak_protocol::chat::ServerPicture,
        path: PathBuf,
    },
    RemoveServerPicture(icebreak_protocol::chat::ServerPicture),
    UndoServerSettings,
    SaveServerSettings,
    CloseServerSettings,
    /// Something done on Roles in a server's settings.
    Roles(RoleInput),
    /// Something done on Emoji in a server's settings.
    Emoji(EmojiInput),
    /// Something done on Stickers in a server's settings.
    Stickers(StickerInput),
    /// Something done on Soundboard in a server's settings.
    Soundboard(SoundInput),
    /// Something done on Integrations or Server Template in a server's settings.
    ServerExtra(ServerExtraInput),
    /// Something done on Members in a server's settings.
    Members(MemberInput),
    /// Something done in Delete Server's or Transfer Ownership's dialog.
    Ownership(OwnershipInput),
    /// Something done on Invites in a server's settings.
    Invites(InviteInput),
    /// Something done on Bans in a server's settings.
    Bans(BanInput),
    /// Something done on Audit Log in a server's settings.
    AuditLog(AuditInput),
    /// Answer the two-factor prompt: use another method, or with none
    /// list them; write the code; have Discord text it again; confirm; or
    /// cancel, which fails the request waiting on it.
    ChooseMfa(Option<icebreak_protocol::chat::MfaMethod>),
    WriteMfa(String),
    ResendMfa,
    ConfirmMfa,
    CancelMfa,
    /// Change how the Discord account stands with someone, from `location`
    /// in Discord's client, such as "ContextMenu". Unfriending and blocking
    /// ask first, through [`Action::AskPerson`].
    ChangeRelationship {
        user: String,
        change: icebreak_protocol::chat::RelationshipChange,
        location: &'static str,
    },
    /// Open a dialog about a Discord user, from their DM's menu or
    /// `location` in Discord's client; carry out what it asks for, with the
    /// note or nickname written; or close it.
    AskPerson {
        user: String,
        ask: PersonAsk,
        location: &'static str,
    },
    AnswerPerson(String),
    /// Take someone out of the open Discord group DM this account owns, at
    /// once, as Discord's Remove From Group does.
    RemoveFromGroup(String),
    /// Save this account's note on a Discord user, as the full profile's
    /// note field does; empty removes it.
    SaveNote {
        user: String,
        note: String,
    },
    ClosePersonDialog,
    // A server member's menu; see `members.rs`.
    /// Put a mention of someone in the open channel's composer.
    MentionPerson(String),
    /// Open the DM with someone and start its call, starting the DM first
    /// with a friend Icebreak has none with.
    CallPerson(String),
    /// Open a dialog about a member of a Discord server, by its server id
    /// or one of its channels' room ids, when this account may. With
    /// [`PersonAsk::ServerNickname`] and this account's own id it changes
    /// its own nickname there.
    AskMember {
        place: String,
        user: String,
        ask: PersonAsk,
    },
    /// Choose a timeout's length or how much a ban deletes, by its index in
    /// [`TIMEOUT_TIMES`] or [`BAN_HISTORY`].
    ChoosePersonOption(usize),
    /// Give a member a role or take it away, or end their timeout, when this
    /// account may; the rest of [`icebreak_protocol::chat::MemberChange`] goes through
    /// [`Action::AskMember`].
    ChangeMember {
        place: String,
        user: String,
        change: icebreak_protocol::chat::MemberChange,
    },
    /// Open the dialog that adds a friend by Discord username, send the
    /// request, or close it.
    OpenAddFriend,
    AddFriend(String),
    CloseAddFriend,
    /// Link a Discord account by QR code, or start again with a new code;
    /// link one with a pasted token; open the captcha Discord asked for
    /// again; with no keyring running on Linux, keep the logins in a file
    /// from now on and link again (with the token, if one was pasted), or
    /// open the guide to setting a keyring up; stop linking; or forget the
    /// linked account on this device.
    LinkDiscord,
    LinkDiscordToken(String),
    OpenDiscordCaptcha,
    KeepDiscordLoginInFile(Option<String>),
    OpenKeyringGuide,
    CancelDiscordLink,
    UnlinkDiscord,
    /// Open Manage Accounts, or close it. Closing it stops linking too.
    OpenManageAccounts,
    CloseManageAccounts,
    /// Open one account's "more" menu in Manage Accounts, or close the one
    /// open with an empty id.
    OpenAccountMenu(String),
    /// Make this Discord account, by id, the active one.
    SwitchDiscordAccount(String),
    /// Log this Discord account, by id, out on this device.
    LogOutDiscordAccount(String),
    /// Open the custom status dialog, set the status, clear it, or close it.
    /// The emoji is a Unicode one or a custom one's `:name:`, which needs Nitro.
    OpenStatusEditor,
    SetCustomStatus {
        emoji: Option<String>,
        text: String,
        clear_after: ClearAfter,
    },
    ClearCustomStatus,
    CloseStatusEditor,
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
    /// Accept the selected Discord message request, or ignore it.
    AnswerRequest(bool),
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
    /// The person used a plugin's menu row or widget.
    #[cfg(feature = "plugins")]
    PluginInput(icebreak_plugins_ui::Input),
    /// Something asked of the plugin system; see [`state::plugins::Action`].
    #[cfg(feature = "plugins")]
    Plugin(crate::state::plugins::Action),
    /// Something asked of Settings → Plugins; see [`state::plugins::page::Request`].
    #[cfg(feature = "plugins")]
    PluginsPage(icebreak_plugins_ui::page::Request),
}
