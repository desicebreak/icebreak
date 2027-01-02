//! What the window asks for search, group chats, channels, invites,
//! servers, links, leaving and the profile editor.

use crate::state::prelude::*;

/// What the window asks for search, group chats, channels, invites,
/// servers, links, leaving and the profile editor, as [`Action::Place`].
pub enum PlaceAction {
    FavoriteChannel {
        room: String,
        favorite: bool,
    },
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
    /// Send the open invite dialog's link to a friend, by their user id.
    InviteFriend(String),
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
    /// Open the dialog that makes a scheduled event in a server, make what
    /// it holds, or close it.
    OpenNewEvent(String),
    CreateEvent(Box<icebreak_model::chat::NewEvent>),
    CloseNewEvent,
    /// Open a rail folder's settings, save the open one's name and colour,
    /// which closes it, or close it.
    OpenFolderSettings(String),
    SaveFolder {
        name: String,
        color: Option<u32>,
    },
    CloseFolderSettings,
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
    CloseProfileEditor,
}
