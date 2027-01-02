//! The small state types of the conversation list, search, forwarding, the image
//! viewer and the people dialogs.

use super::*;
use icebreak_model::chat::{
    Attachment, CustomEmoji, DiscoverableServer, PlaceUses, SearchHit, SearchSort,
};
use icebreak_protocol::chat::PickedPicture;

pub const CAPTCHA_NOTICE: &str = "Discord asked for a captcha. Complete it in your browser.";

/// How many people the composer suggests for an `@` word, and how many roles
/// and groups after them.
pub const MENTION_SUGGESTIONS: usize = 8;
pub const MENTION_GROUPS: usize = 4;

/// The end of the typing line after two or more names.
pub const ARE_TYPING: &str = " are typing...";

/// Discord's client starts a slowmode's wait this much past its length.
pub const SLOWMODE_MARGIN_MS: u64 = 100;

pub const STOPPED: &str = "The connection has stopped. Restart Icebreak to restore your session.";

/// Reactions offered before someone has used any, in order, outside
/// Discord.
pub const DEFAULT_REACTIONS: [&str; 4] = ["👍", "❤️", "😂", "🎉"];
/// What Discord's client counts an account's reactions from before it has
/// any, by Discord's names, most first (it adds 100, thumbsup and
/// thumbsdown twice, the rest once).
pub const DISCORD_SEEDED_REACTIONS: [&str; 10] = [
    "100",
    "thumbsup",
    "thumbsdown",
    "heart",
    "point_up",
    "eyes",
    "weary",
    "laughing",
    "white_check_mark",
    "x",
];
/// What Discord's message bar fills its quick reactions with when the
/// account's own leave room: 💯 😆 💖.
pub const DISCORD_FALLBACK_REACTIONS: [&str; 3] = ["💯", "😆", "💖"];

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum Navigation {
    #[default]
    DirectMessages,
    Favorites,
    Server(String),
}

/// The dialog for starting a DM, while it's open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewDm {
    pub query: String,
    /// Who each network found for the query.
    pub discord: Vec<Contact>,
    pub matrix: Vec<Contact>,
    /// A DM is starting.
    pub starting: bool,
    pub error: Option<String>,
}

/// Adding an account while it's under way, as its network's session
/// reports it ([`icebreak_protocol::backend::SignInProgress`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SignInPhase {
    /// Enter a code without resubmitting the password.
    Challenge(icebreak_protocol::backend::SignInChallenge),
    CheckingCode,
    /// Icebreak is asking the network for a code.
    Starting,
    /// The network is checking the answers, such as a pasted token.
    Checking,
    /// The code to scan, as the address it carries.
    Code(String),
    /// Someone scanned it, by their name, and confirms on their device.
    Scanned(String),
    /// They confirmed, and the network wants a captcha solved first, on the
    /// page at this address, open in the browser.
    Captcha(String),
    /// No keyring is running on this Linux desktop to keep the login in:
    /// keeping it in a file is offered
    /// ([`icebreak_protocol::backend::IN_FILE`]), and [`KEYRING_GUIDE`]
    /// beside it.
    NoKeyring,
    Failed(String),
}

/// Where setting up a keyring on Linux is explained, for
/// [`SettingsAction::OpenKeyringGuide`].
pub const KEYRING_GUIDE: &str = "https://github.com/desicebreak/icebreak/blob/main/docs/keyring.md";

/// Why Icebreak stopped reconnecting to Discord.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscordStopped {
    /// What happened and what to do, in words for the person.
    pub reason: String,
    /// Discord refused the saved login: linking the account again is the
    /// way back.
    pub relink: bool,
    /// The person closed the dialog that said so; a banner still does.
    pub seen: bool,
}

/// Manage Accounts, the dialog that lists the Discord accounts linked on
/// this device, while it's open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ManageAccounts {
    /// The account whose "more" menu is open, by id.
    pub menu: Option<String>,
}

/// The dialog that sends a friend request by Discord username.
#[derive(Clone, Debug, Default)]
pub struct AddFriend {
    pub sending: bool,
    /// The last request's outcome: who it went to, or why it didn't.
    pub outcome: Option<Result<String, String>>,
}

/// A dialog from a Discord DM's or member's menu about its person: writing
/// a note or a friend nickname, confirming an unfriending or a block, or in
/// a server, their nickname, a timeout, a kick or a ban.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersonDialog {
    pub user: String,
    /// Their name, as the DM or the server shows it.
    pub name: String,
    pub ask: PersonAsk,
    /// Where in Discord's client it was asked from, which unfriending and
    /// blocking tell Discord, such as "ContextMenu".
    pub location: &'static str,
    /// The note, nickname or reason as it stands; `None` while the note is
    /// on its way.
    pub text: Option<String>,
    pub saving: bool,
    pub error: Option<String>,
    /// The Discord server, by its server id, for a member's dialog; the
    /// group DM, by its room id, for making someone its owner.
    pub server: Option<String>,
    /// Which of a timeout's [`TIMEOUT_TIMES`], or of a ban's
    /// [`BAN_HISTORY`], is chosen.
    pub choice: usize,
}

/// What a [`PersonDialog`] asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PersonAsk {
    /// Whether to start a call with them, unless told not to ask again.
    Call,
    Note,
    /// The nickname this account gives a friend.
    Nickname,
    Unfriend,
    Block,
    /// Make another member of the open Discord group DM its owner.
    TransferGroupOwnership,
    // A server member's, with [`SettingsAction::AskMember`].
    /// Their nickname in the server, this account's own included.
    ServerNickname,
    Timeout,
    Kick,
    Ban,
}

/// The dialog that sets the Discord custom status.
#[derive(Clone, Debug, Default)]
pub struct StatusEditor {
    pub saving: bool,
    pub error: Option<String>,
}

/// When a custom status clears itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClearAfter {
    Never,
    Minutes(u32),
    /// At the next local midnight.
    Today,
}

impl ClearAfter {
    /// Unix milliseconds when it clears, from `now`.
    pub fn at(self, now: chrono::DateTime<chrono::Local>) -> Option<u64> {
        let at = match self {
            ClearAfter::Never => return None,
            ClearAfter::Minutes(minutes) => now + chrono::Duration::minutes(minutes.into()),
            ClearAfter::Today => now
                .date_naive()
                .succ_opt()?
                .and_hms_opt(0, 0, 0)?
                .and_local_timezone(chrono::Local)
                .earliest()?,
        };
        u64::try_from(at.timestamp_millis()).ok()
    }
}

impl NewDm {
    /// Everyone found, Discord's first.
    pub fn people(&self) -> impl Iterator<Item = &Contact> {
        self.discord.iter().chain(&self.matrix)
    }
}

/// A DM's pinned messages, while their list is open.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pins {
    pub room: String,
    /// The latest pinned first; `None` while they're on their way.
    pub messages: Option<Result<Vec<ChatMessage>, String>>,
}

/// A room's newest messages, peeked at without opening or reading it, while
/// the peek shows. They go when it closes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Peek {
    pub room: String,
    /// Oldest first; `None` while they're on their way.
    pub messages: Option<Result<Vec<ChatMessage>, String>>,
}
/// The most of this account's recent mentions Icebreak keeps, which is all
/// Discord's page sends.
pub const RECENT_MENTIONS: usize = 100;

/// A search, while its results show: of a DM, or of a whole Discord server,
/// which stays open while its channels do.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Search {
    /// Where it looks: a DM's room id, or a Discord server's id.
    pub place: String,
    pub query: String,
    pub sort: SearchSort,
    /// The words Discord was asked for, which the results highlight.
    pub words: String,
    /// How many messages it found in all, and the page of them shown, in
    /// `sort`'s order, from 0.
    pub total: u32,
    pub page: u32,
    pub results: Vec<SearchHit>,
    /// A page of results is on its way.
    pub loading: bool,
    /// Discord is indexing what's searched, before it finds anything.
    pub indexing: bool,
    /// Discord found some but is still indexing older messages.
    pub indexing_older: bool,
    pub error: Option<String>,
    /// The results from people this account blocked or ignores show, as
    /// they don't until asked for.
    pub show_hidden: bool,
}

/// How many results a page of a search holds, as Discord sends them, and
/// the most pages Discord's client goes to.
pub const SEARCH_PAGE: u32 = 25;
pub const SEARCH_PAGES: u32 = 400;

impl Search {
    /// How many pages its results take, at most [`SEARCH_PAGES`].
    pub fn pages(&self) -> u32 {
        self.total
            .min(SEARCH_PAGE * SEARCH_PAGES)
            .div_ceil(SEARCH_PAGE)
    }
}

/// Active Discord voice message recording in the composer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VoiceRecording {
    pub room: String,
    pub duration_ms: u64,
    /// Recent live amplitude bars (`0..=255`).
    pub levels: Vec<u8>,
    pub sending: bool,
    pub error: Option<String>,
}

/// Adding friends to a DM, while the picker is open: to a one-to-one DM
/// it makes a new group, with the other person too.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AddPeople {
    pub room: String,
    pub query: String,
    /// The friends chosen, by user id, in the order chosen.
    pub chosen: Vec<String>,
    pub adding: bool,
    pub error: Option<String>,
}

/// Discord's Edit Group dialog for a group DM's name and icon.
#[derive(Clone, Debug, Default)]
pub struct GroupEdit {
    pub room: String,
    /// The name field: the group's own name to start with, or empty for a
    /// group without one.
    pub name: String,
    pub initial_name: String,
    /// What the empty field suggests: the members' names such a group goes
    /// by.
    pub placeholder: String,
    /// Pending icon change: `None` keeps current, `Some(None)` removes it,
    /// `Some(Some(picture))` previews and uploads the chosen image.
    pub icon: Option<Option<PickedPicture>>,
    pub reading_icon: bool,
    pub has_icon: bool,
    pub saving: bool,
    pub error: Option<String>,
    /// Closing with changes unsaved asks first, as Discord's "Discard
    /// unsaved changes?" does.
    pub discarding: bool,
}

impl GroupEdit {
    /// Whether Save would change anything: the name, trimmed, or the icon.
    pub fn changed(&self) -> bool {
        self.name.trim() != self.initial_name.trim() || self.icon.is_some()
    }
}

/// Maximum length of a Discord group DM name, in characters.
pub const GROUP_NAME_LIMIT: usize = 100;

/// The most people in a Discord group DM, this account included.
pub const GROUP_LIMIT: usize = 10;

/// The most conversations a message is forwarded to at once, as Discord's
/// client allows.
pub const FORWARD_LIMIT: usize = 5;

/// A message being forwarded, while its dialog is open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Forwarding {
    /// The room the message is in, and its item there.
    pub room: String,
    pub item: String,
    /// What the dialog shows of it: its text, or its first file's name.
    pub quote: String,
    /// The conversations chosen, in the order chosen, up to
    /// [`FORWARD_LIMIT`].
    pub chosen: Vec<String>,
    /// The message added to it when it was last sent, which the dialog
    /// shows again after a failure.
    pub note: String,
    /// Why it couldn't be forwarded to those chosen, after a try that
    /// failed there.
    pub error: Option<String>,
    /// What the dialog's search looks for.
    pub query: String,
    /// Those chosen when the search last changed, which list first while
    /// it's empty; see [`AppState::forward_places`].
    pub pinned: Vec<String>,
}

/// The conversations this account used, which rank where a message is
/// forwarded and where the quick switcher goes; see
/// [`AppState::forward_places`] and [`AppState::switcher_places`].
#[derive(Default)]
pub struct PlacesUsed {
    /// By Discord server or channel id, as Discord's clients counted them,
    /// with this session's uses added.
    pub uses: HashMap<String, PlaceUses>,
    /// This session's uses, by channel id, added again to each count that
    /// comes.
    pub pending: Vec<(String, u64)>,
    /// The conversations opened this session, of every network, the latest
    /// first, up to sixteen.
    pub visited: Vec<String>,
    /// Discord's counts came, or were asked for.
    pub fresh: bool,
    pub asked: bool,
    /// Counts changes to the counts and to those opened lately.
    pub changes: u64,
}

/// A forward sent, until each conversation it went to answers.
pub struct ForwardSent {
    pub request: u64,
    pub forwarding: Forwarding,
    pub waiting: Vec<String>,
    /// Where it wasn't forwarded, and why.
    pub failed: Vec<(String, String)>,
    /// Where the message added to it wasn't sent, and why.
    pub notes_unsent: Vec<(String, String)>,
}

/// An image attachment shown large, and the message's other images to step to.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Viewer {
    pub item: String,
    pub request: u64,
    pub attachments: Vec<ViewedAttachment>,
    /// The attachment shown, by its place in the message.
    pub index: usize,
    /// Images at viewing size by attachment: `None` while one downloads,
    /// else the image or why it can't show.
    pub pictures: HashMap<usize, Option<Result<Arc<Picture>, &'static str>>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ViewedAttachment {
    pub name: String,
    pub size: Option<u64>,
    pub image: bool,
    pub url: Option<String>,
}

impl Viewer {
    /// Indexes and cached pictures are valid only for the same attachment list.
    pub fn showing(&self, message: &ChatMessage) -> bool {
        message.attachments.len() == self.attachments.len()
            && message
                .attachments
                .iter()
                .zip(&self.attachments)
                .all(|(file, kept)| {
                    file.name == kept.name
                        && file.size == kept.size
                        && file.image == kept.image
                        && attachment_address(file) == kept.url.as_deref()
                })
    }
}

pub fn attachment_address(file: &Attachment) -> Option<&str> {
    let url = file.url.as_deref()?;
    // The signature on a Discord attachment can change without changing the file.
    if url.starts_with("https://cdn.discordapp.com/attachments/")
        || url.starts_with("https://media.discordapp.net/attachments/")
    {
        Some(url.split_once('?').map_or(url, |(path, _)| path))
    } else {
        Some(url)
    }
}

/// A person's profile card: beside the member list, or large over the window.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProfileView {
    pub profile: Profile,
    pub large: bool,
    /// The rest of a Discord profile is on its way.
    pub loading: bool,
    /// It shows the profile Icebreak kept from before while Discord's comes.
    pub kept: bool,
    /// Why Discord didn't give the rest.
    pub note: Option<String>,
    /// The full profile's Board, Activity or Wishlist tab has been opened,
    /// so a profile that comes later is asked after in turn.
    pub board_open: bool,
    pub activity_open: bool,
    pub wishlist_open: bool,
}

/// A tab on the full profile that asks Discord for more when it first opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileTab {
    Board,
    Activity,
    Wishlist,
}

/// A screen the top of the DM list opens in place of a conversation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DmScreen {
    /// The Discord friends list.
    Friends,
    /// Friend requests, message requests and spam.
    Requests,
    /// Discord Server Discovery.
    Discover,
}

/// State of the Server Discovery screen while it is open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiscoverState {
    /// 0 = All, 1 = Gaming, 2 = Music, 3 = Entertainment, 5 = Science & Tech, 6 = Education.
    pub category: u32,
    /// What the search field holds, as typed.
    pub query: String,
    /// The query the results are for, set when a search is submitted;
    /// categories and Load more keep to it, as Discord's client keeps to
    /// its fetched query.
    pub searched: String,
    pub loading: bool,
    pub guilds: Vec<DiscoverableServer>,
    pub total: u64,
    pub error: Option<String>,
}

/// Somewhere the main area shows, which the title bar's back and forward
/// arrows return to. Settings are not one: they open over the window, as in
/// Discord's client.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HistoryPlace {
    /// A conversation, by its room id.
    Room(String),
    /// A screen of the DM list.
    Dm(DmScreen),
    /// Browse Channels, for the server with this id.
    Browse(String),
}

/// A role someone clicked in a message: its name and the members known to have it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RoleView {
    pub id: String,
    pub name: String,
    pub color: Option<u32>,
    /// `None` while they're on their way.
    pub members: Option<Vec<ChatMember>>,
}

/// What the composer's next send does in a room, besides sending a new message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Compose {
    Reply {
        item: String,
        author: String,
        body: String,
        has_image: bool,
        emoji: Vec<CustomEmoji>,
        /// Whether the reply notifies the person it replies to.
        ping: bool,
    },
}

/// A message of this account's being edited in place, as Discord's inline
/// editor does: its own field, apart from the room's draft and from a reply
/// the composer has open. One message is edited at a time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Editing {
    /// The room the message is in, which may be the thread beside.
    pub room: String,
    pub item: String,
    /// The text as it stands in the field.
    pub text: String,
    /// The text the field started with, to tell an edit that changed nothing.
    pub original: String,
}

/// How the linked Discord account stands with someone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relation {
    Me,
    Friend,
    /// They sent this account a friend request.
    Incoming,
    /// This account sent them one.
    Outgoing,
    /// A bot or an app, which Discord refuses friend requests to.
    Bot,
    Stranger,
}
