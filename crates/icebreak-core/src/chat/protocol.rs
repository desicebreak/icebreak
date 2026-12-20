//! What the UI and the networks say to each other: `Command` and `Event`, and
//! the payloads they carry.
use std::{collections::HashMap, path::PathBuf, sync::Arc};

use crate::{network::Network, voice};

use super::model::*;

/// How loading history ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum History {
    /// It's in the timeline. With `start` the room's first message is
    /// loaded, so there's nothing before it; with `present` its newest is,
    /// so the timeline follows live messages. Without `present` it's a
    /// window of older messages, which live ones don't go in.
    Loaded { start: bool, present: bool },
    /// It failed, and [`Event::RoomError`] said why.
    Failed,
}

/// Which history a page loaded; see [`Event::HistoryLoaded`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// [`Command::Earlier`].
    Earlier,
    /// [`Command::Later`].
    Later,
    /// [`Command::Around`].
    Around,
    /// What's kept of a Discord channel shows, with its newest page on its way,
    /// which may bring messages newer than those: a "New" divider waits for it.
    Kept,
    /// The newest page of a Discord channel, as it opens or loads again:
    /// what shows of it by then is all there is.
    Latest,
}

pub enum Start {
    Restore,
    Login {
        homeserver: String,
        username: String,
        password: String,
    },
}

/// How a message goes, besides what it says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SendOptions {
    /// A reply that doesn't notify the person it replies to.
    pub quiet_reply: bool,
    /// A message that notifies nobody, as Discord's `@silent` sends it.
    pub silent: bool,
}

/// What the UI asks of the networks and voice. [`Command::route`] decides
/// which of them carries out each one.
#[derive(Clone)]
pub enum Command {
    Voice(voice::Command),
    /// For the linked Discord account alone.
    Discord(DiscordCommand),
    /// Show a room. Every network hears it, so each closes its own open room
    /// when another network's room opens.
    Open(String),
    /// Show a Discord thread, by room id, beside the open room, as Discord
    /// opens a thread from its channel; or with none, stop. Its timeline
    /// comes as the open room's does.
    Aside(Option<String>),
    /// Close the open room, on every network.
    CloseRoom,
    /// Queue a Markdown message, optionally replying to an item, with the
    /// files at `files`. Matrix sends each file as its own message, then the
    /// text.
    Send {
        room: String,
        body: String,
        reply: Option<String>,
        options: SendOptions,
        files: Vec<OutgoingFile>,
    },
    Edit {
        room: String,
        item: String,
        body: String,
    },
    /// Forward an item of the open room to `target`, then send `note` there
    /// as a message of its own, if any. On Discord, `silent` notifies
    /// nobody of either, as `@silent` does.
    Forward {
        request: u64,
        room: String,
        item: String,
        target: String,
        note: Option<String>,
        silent: bool,
    },
    React {
        room: String,
        item: String,
        key: String,
    },
    /// Who reacted to an item with `key`: up to `limit` of them, after the
    /// one with id `after`. [`Event::Reactors`] follows.
    Reactors {
        room: String,
        item: String,
        key: String,
        after: Option<String>,
        limit: u32,
    },
    /// Vote for `answers` of a Discord poll in place of this account's vote;
    /// none takes it back.
    Vote {
        room: String,
        item: String,
        answers: Vec<u64>,
    },
    /// Post a poll in a Discord conversation. [`Event::PollPosted`] follows.
    SendPoll {
        room: String,
        poll: NewPoll,
    },
    /// Close this account's Discord poll now.
    EndPoll {
        room: String,
        item: String,
    },
    /// Who voted for `answer` of a Discord poll, as [`Command::Reactors`]
    /// asks who reacted. [`Event::Reactors`] follows, with the answer's id
    /// as its key.
    Voters {
        room: String,
        item: String,
        answer: u64,
        after: Option<String>,
        limit: u32,
    },
    /// Remove someone else's reaction to an item, as a Discord moderator.
    RemoveReactor {
        room: String,
        item: String,
        key: String,
        user: String,
    },
    Delete {
        room: String,
        item: String,
    },
    /// Pin a Discord message to its channel's pinned messages, or unpin it.
    Pin {
        room: String,
        item: String,
        pinned: bool,
    },
    /// Suppresses all embeds on a Discord message for everyone in `room`.
    SuppressEmbeds {
        room: String,
        item: String,
    },
    Retry {
        room: String,
        item: String,
    },
    Cancel {
        room: String,
        item: String,
    },
    /// Save the attachment at `index` in an item's attachments.
    SaveAttachment {
        room: String,
        item: String,
        index: usize,
        path: PathBuf,
    },
    /// Download the picture of the attachment at `index` in an item's
    /// attachments, for the clipboard; it arrives as [`Event::Copied`].
    CopyAttachment {
        room: String,
        item: String,
        index: usize,
    },
    /// Download an image attachment at viewing size; it arrives as
    /// [`Event::Image`].
    ViewImage {
        request: u64,
        room: String,
        item: String,
        index: usize,
    },
    /// Play an attachment's video where its poster shows, at most `width`
    /// by `height` pixels, on `speakers`, stopping any other; it goes as
    /// [`Event::Video`].
    PlayVideo {
        room: String,
        item: String,
        index: usize,
        width: u32,
        height: u32,
        speakers: Option<String>,
    },
    /// Control the video playing.
    Video(VideoCommand),
    /// Play a voice message's recording on `speakers`, from where it was
    /// paused, or from the start in place of any other; it goes as
    /// [`Event::VoiceMessage`].
    PlayVoiceMessage {
        room: String,
        item: String,
        speakers: Option<String>,
        tuning: VoiceTuning,
    },
    /// Move a voice message to `at_ms` into its recording, playing or
    /// paused as it was; in place of any other, it loads to wait there
    /// paused on `speakers`.
    MoveVoiceMessage {
        room: String,
        item: String,
        at_ms: u64,
        speakers: Option<String>,
        tuning: VoiceTuning,
    },
    /// Pause the voice message playing.
    PauseVoiceMessage,
    /// Play the voice message playing as fast and loud as this says.
    TuneVoiceMessage(VoiceTuning),
    /// Look for people to start a DM with; each network answers with
    /// [`Event::People`].
    FindPeople {
        query: String,
    },
    /// Open the DM with someone [`Event::People`] found, starting it if there's none;
    /// [`Event::DmStarted`] follows.
    StartDm {
        id: String,
        discord: bool,
    },
    /// This account is typing in a room, or stopped. Backends tell others no more
    /// often than their network expects.
    Typing {
        room: String,
        typing: bool,
    },
    /// Mark a room read up to its newest message. Matrix sends a read
    /// receipt; Discord marks it read in Icebreak, and on Discord with `sync`.
    MarkRead {
        room: String,
        sync: bool,
    },
    /// Store a room's composer text in the encrypted session store; empty text clears it.
    SaveDraft {
        room: String,
        body: String,
    },
    /// Load the page of history before the room's oldest loaded message;
    /// [`Event::HistoryLoaded`] follows. A backend loads one page at a time
    /// per room, and answers at once when the first message is loaded.
    Earlier(String),
    /// Load the page after the newest message of a window of older
    /// messages, which [`Command::Around`] opened; [`Event::HistoryLoaded`]
    /// follows, and says when the window reached the newest message.
    Later(String),
    /// Show the messages around an item of the open room in place of its
    /// timeline: a window of older messages, unless it reaches the newest.
    /// [`Event::HistoryLoaded`] answers first; the timeline follows, the
    /// window or, when loading it failed, what was shown. Any page of
    /// history on its way is dropped.
    Around {
        room: String,
        item: String,
    },
    /// Show the room's newest messages again in place of a window of older
    /// ones, reusing those the backend kept where it can.
    Present(String),
    /// The timeline items in or near the viewport. Only their image previews
    /// need decoding; metadata for other loaded items stays available. While
    /// the timeline follows its newest message, `at_end`, a busy one lets go
    /// of its oldest; rows above go without moving it only then.
    VisibleMessages {
        room: String,
        items: Vec<String>,
        at_end: bool,
    },
    Recover(String),
    RefreshTrust,
    RetrySync,
    Logout,
}

/// The services Discord's client offers to link, and their names and
/// colours; see `icebreak_discord::connected_apps`.
#[cfg(feature = "discord")]
pub use icebreak_discord::connected_apps::{
    ADDABLE as ADDABLE_SERVICES, service_colour, service_name,
};

/// An account on another service linked to the Discord account, as
/// Settings' Connected Apps lists it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LinkedAccount {
    /// The account's id on its service.
    pub id: String,
    /// The service, as Discord names it: `spotify`, `steam`.
    pub kind: String,
    pub name: String,
    pub verified: bool,
    /// Discord stopped trusting the link; it needs linking again.
    pub revoked: bool,
    /// Shown on the account's profile.
    pub on_profile: bool,
    /// What it does shows as the account's status.
    pub show_activity: bool,
    /// Whether its service can show what it does as a status at all.
    pub has_activity: bool,
}

/// An application the Discord account authorized.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AuthorizedApp {
    /// The authorization's id, which deauthorizing names.
    pub id: String,
    pub name: String,
    pub description: String,
    pub icon: Option<String>,
    /// What it may do, in the words of Discord's authorization page.
    pub permissions: Vec<String>,
    /// When it was authorized, in Unix milliseconds.
    pub authorized_ms: u64,
    pub terms_url: Option<String>,
    pub privacy_url: Option<String>,
}

/// What [`DiscordCommand::LoadConnectedApps`] found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConnectedApps {
    pub accounts: Vec<LinkedAccount>,
    pub apps: Vec<AuthorizedApp>,
}

/// What Discord returned for a server's onboarding and/or membership
/// verification flow.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OnboardingData {
    pub prompts: Vec<OnboardingPrompt>,
    pub responses: Vec<String>,
    pub verification: Option<VerificationForm>,
}

/// One onboarding question presented by a server.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OnboardingPrompt {
    pub id: String,
    pub title: String,
    pub single_select: bool,
    pub required: bool,
    pub in_onboarding: bool,
    pub options: Vec<OnboardingOption>,
}

/// One selectable answer to an [`OnboardingPrompt`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OnboardingOption {
    pub id: String,
    pub title: String,
    pub description: String,
    pub emoji: Option<ShownEmoji>,
}

/// A server's membership verification / rules screening form.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VerificationForm {
    pub version: Option<String>,
    pub description: Option<String>,
    pub fields: Vec<VerificationField>,
}

/// One field of a server's membership verification form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerificationField {
    pub kind: VerificationKind,
    pub label: String,
    pub required: bool,
    pub values: Vec<String>,
    pub choices: Vec<String>,
    pub answer: Option<VerificationAnswer>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VerificationKind {
    Terms,
    TextInput,
    Paragraph,
    MultipleChoice,
    Other(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VerificationAnswer {
    Terms(bool),
    Text(String),
    Choice(usize),
}

/// Onboarding answers sent back to Discord when submitting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnboardingSubmission {
    pub responses: Vec<String>,
    pub prompts_seen: Vec<(String, u64)>,
    pub responses_seen: Vec<(String, u64)>,
    /// True when updating existing answers (`PUT`) rather than initial onboarding (`POST`).
    pub update: bool,
}

/// What a Discord server's scheduled event shows from its link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventPreview {
    /// The event and its server, by their Discord ids.
    pub event: String,
    pub guild: String,
    pub name: String,
    /// What the event says about itself, when it says anything.
    pub description: Option<String>,
    /// When it starts and ends, in Unix seconds.
    pub starts_at: u64,
    pub ends_at: Option<u64>,
    /// The channel it happens in, by its room id, or where it happens
    /// when it happens somewhere else.
    pub room: Option<String>,
    pub location: Option<String>,
    /// Who made the event, when Discord says, and how many people are
    /// interested, when it counts them.
    pub creator: Option<String>,
    pub interested_count: Option<u64>,
    /// The event is going on now, or has ended or was canceled.
    pub active: bool,
    pub over: bool,
    /// This account is interested in the event.
    pub interested: bool,
}

/// What a Discord gift, such as Nitro, shows before it is redeemed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GiftPreview {
    /// What the gift grants, such as "Nitro", and the name of the
    /// subscription plan it grants, when it is one.
    pub name: String,
    pub plan: Option<String>,
    /// Who made the gift, by the name Discord shows for them, when it
    /// says.
    pub gifter: Option<String>,
    /// This account has redeemed the gift already.
    pub redeemed: bool,
    /// Every use of the gift has been redeemed, by anyone.
    pub spent: bool,
    /// Only Discord can redeem the gift: it needs a payment source, or
    /// it's from a promotion. Icebreak offers its link in the browser.
    pub in_discord: bool,
}

impl GiftPreview {
    /// Whether this account may still redeem the gift here.
    pub fn redeemable(&self) -> bool {
        !self.redeemed && !self.spent && !self.in_discord
    }
}

/// A server an application could be added to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OAuthGuild {
    /// The server, by its Discord id, its name and its icon's address.
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
    /// This account may add applications to the server.
    pub can_add: bool,
}

/// What authorizing a Discord application from its link shows first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OAuthPreview {
    /// The link's query, which names the dialog the preview is for.
    /// Authorizing reads the link again, so it sends what this shows.
    pub query: String,
    /// The application, what it says about itself, and its icon.
    pub name: String,
    pub about: Option<String>,
    pub icon: Option<String>,
    /// The bot the link would add, when it adds one.
    pub bot: Option<String>,
    /// What each scope it asks for lets it do, in the words of Discord's
    /// authorization page, and a bot's permissions in the server.
    pub wants: Vec<&'static str>,
    pub permissions: Option<u64>,
    /// It asks to control the person's Discord client (the `rpc` scope).
    pub controls_client: bool,
    /// This account authorized it for these scopes before.
    pub authorized: bool,
    /// Where Discord sends the person afterwards, for a sign-in flow.
    pub redirect: Option<String>,
    /// It installs to a server, whose picking the link may lock to
    /// `wanted_guild`; the servers it could go to.
    pub guild_install: bool,
    pub guild_locked: bool,
    pub wanted_guild: Option<String>,
    pub guilds: Vec<OAuthGuild>,
}

/// A use of a bot's control or form, as [`DiscordCommand::Interact`] sends
/// it; `discord_text` turns it into Discord's body.
#[derive(Clone, Debug, PartialEq)]
pub enum Interaction {
    /// A button clicked, or options picked in a select menu, under a message.
    Component {
        nonce: String,
        /// None in a DM.
        guild: Option<String>,
        channel: String,
        message: String,
        message_flags: u64,
        /// The message's `application_id`, or else its author's id, which a
        /// bot's user shares with its app, as Discord's client sends it.
        application: String,
        /// 2 for a button, 3 and 5-8 for the select menus.
        component_type: u64,
        custom_id: String,
        /// The options picked, for a select menu.
        values: Option<Vec<String>>,
    },
    /// A form a bot opened, submitted with what was entered.
    Modal {
        nonce: String,
        guild: Option<String>,
        channel: String,
        application: String,
        id: String,
        custom_id: String,
        /// A file upload's `values` are its files' places in `files`, as
        /// `"0"` for the first.
        components: serde_json::Value,
        /// The files its file uploads carry, which go in the same request.
        files: Vec<PathBuf>,
    },
}

impl Interaction {
    pub fn nonce(&self) -> &str {
        match self {
            Self::Component { nonce, .. } | Self::Modal { nonce, .. } => nonce,
        }
    }
}

/// An app command to run or to complete, with the options entered so far;
/// `discord_text/interactions.rs` sends it.
#[derive(Clone, Debug, PartialEq)]
pub struct CommandRun {
    pub nonce: String,
    pub room: String,
    pub application: String,
    /// The command as Discord's index gives it.
    pub command: Arc<serde_json::Value>,
    /// The options as `/interactions` takes them: `{type, name, value}`
    /// each, a subcommand or group as `{type: 1 or 2, name, options}`. A
    /// file option's `value` is its index in `files` as a string, `"0"`
    /// for the first. For an autocomplete, the option being typed has
    /// `focused: true`.
    pub options: serde_json::Value,
    /// The message or user a context-menu command acts on.
    pub target: Option<String>,
    /// The files of its attachment options, in order, which go in the same
    /// request: an attachment option's `value` is its file's place here, as
    /// `"0"`. An autocomplete sends none.
    pub files: Vec<PathBuf>,
}

/// What a plugin asks of the linked Discord account that is answered later,
/// once Discord or Spotify has: [`Event::PluginAnswered`] carries the answer
/// back under the plugin's own call.
#[cfg(feature = "plugins")]
#[derive(Clone, Debug)]
pub enum PluginAsk {
    /// Round 14b's calls Discord answers (`discord_text/plugin_more.rs`).
    More(crate::plugins::bridge::more_calls::MoreCall),
    /// `activity.set` and `activity.clear`.
    Activity(Option<Box<icebreak_plugin_api::account::ActivitySet>>),
    /// `profile.set`'s bio and pronouns; the custom status goes the way a
    /// person's does.
    Profile {
        bio: Option<String>,
        pronouns: Option<String>,
    },
    /// `messages.search`.
    Search(icebreak_plugin_api::account::SearchRequest),
    /// `account.sessions`.
    Sessions,
    /// `relationships.affinities`.
    Affinities(icebreak_plugin_api::account::AffinitiesRequest),
    /// `messages.get` and `messages.history` of a conversation the window
    /// doesn't hold.
    Messages {
        room: String,
        message: Option<String>,
        before: Option<String>,
        /// A page from after this message, going forward in time.
        after: Option<String>,
        limit: Option<usize>,
    },
    /// `servers.details`.
    ServerDetails { server: String },
    /// `servers.list`.
    Servers,
    /// `people.profile`, with what the open member list says they do.
    PersonProfile {
        person: String,
        server: Option<String>,
        activities: Activities,
    },
    /// `people.friends`, or `people.blocked`.
    Relations { blocked: bool },
    /// `gifs.favourites`.
    FavouriteGifs,
    /// `media.get` for a file the picture store doesn't hold.
    Media { url: String },
    /// `people.badges`.
    Badges {
        person: String,
        server: Option<String>,
    },
    /// `messages.voice`: a recording sent as a voice message.
    Voice {
        room: String,
        path: std::path::PathBuf,
        duration_ms: u64,
        waveform: String,
    },
    /// The `spotify.*` calls.
    Spotify(icebreak_plugin_api::account::SpotifyAction),
    /// `discord.invite`, by the invite's code.
    Invite { code: String },
    /// `discord.moderate`, checked: the server's and the member's Discord ids.
    Moderate(icebreak_plugin_api::call::Moderate),
    /// `servers.arrange`, checked: each entry a folder (its Discord id, name
    /// and colour) or one server, by its Discord id.
    Arrange(Vec<ArrangedEntry>),
}

/// One place of the server list `servers.arrange` writes: a folder by its
/// Discord id (empty for a server on its own), its name and colour, and its
/// servers' Discord ids.
#[cfg(feature = "plugins")]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ArrangedEntry {
    pub folder: String,
    pub name: Option<String>,
    pub color: Option<u32>,
    pub servers: Vec<String>,
}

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

/// What Emoji asks of Discord. Each is followed by the server's emoji
/// again, as Discord's client fetches them after GUILD_EMOJIS_UPDATE.
#[derive(Clone, Debug)]
pub enum EmojiAction {
    Reload,
    /// A new emoji: its name and its picture, read for it.
    Upload {
        name: String,
        picture: PickedPicture,
    },
    Rename {
        id: String,
        name: String,
    },
    Delete(String),
}

/// What Stickers asks of Discord; each is followed by the stickers again.
#[derive(Clone, Debug)]
pub enum StickerAction {
    /// A new sticker: what the form says, and its file, read for it.
    Upload {
        form: StickerForm,
        file: PickedPicture,
    },
    Edit {
        id: String,
        form: StickerForm,
    },
    Delete(String),
}

/// A sticker's name, related emoji, as a Unicode emoji or a custom emoji's
/// id, and description, which may be empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StickerForm {
    pub name: String,
    pub tags: String,
    pub description: String,
}

/// What Soundboard in Server Settings asks of Discord.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SoundAction {
    Upload {
        form: SoundForm,
        file: PickedSound,
    },
    Edit {
        id: String,
        form: SoundForm,
        emoji_id: Option<String>,
    },
    Delete(String),
}

/// A soundboard sound's editable fields: name (2-32 chars), volume percentage
/// (0-100), and optional emoji name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SoundForm {
    pub name: String,
    pub volume_pct: u8,
    pub emoji_name: Option<String>,
}

impl Default for SoundForm {
    fn default() -> Self {
        Self {
            name: String::new(),
            volume_pct: 100,
            emoji_name: None,
        }
    }
}

/// An MP3 or OGG file validated and encoded as a data URI for upload.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PickedSound {
    pub data_uri: String,
    pub size: usize,
}

/// Which members Members asks Discord for: those named like `text`, in an
/// order, Discord's `sort`, 0 for its own, after a member's join time in
/// Unix milliseconds and user id, `limit` at most, 0 for Discord's chunk of
/// 250.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MembersQuery {
    pub text: String,
    pub sort: u8,
    pub after: Option<(u64, String)>,
    pub limit: usize,
}

/// How many members Discord sends at a time, at least, as Discord's client
/// asks: five pages, or 250; a chunk this full may have more after it.
pub const MEMBERS_CHUNK: usize = 250;

impl MembersQuery {
    /// How many Discord is asked for.
    pub fn chunk(&self) -> usize {
        if self.limit == 0 {
            MEMBERS_CHUNK
        } else {
            self.limit
        }
    }
}

/// What Invites asks of Discord.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InvitesAction {
    /// The list again, as after making one.
    Reload,
    Revoke(String),
    /// Pause invites, DMs or both for some hours, or resume both.
    Pause {
        invites: bool,
        dms: bool,
        hours: u8,
    },
}

/// What Bans asks of Discord.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BansAction {
    /// The next batch, after a user's id; [`Event::BansLoaded`] follows.
    More(String),
    /// Bans of users named, or by id, as Discord's search finds them;
    /// [`Event::BansLoaded`] follows.
    Search(String),
    /// Lift a user's ban; [`Event::Unbanned`] follows.
    Unban(String),
}

/// What Roles does at once: each but [`RoleAction::Members`] and
/// [`RoleAction::FindMembers`] is followed by [`Event::ServerSettingsSaved`]
/// with the roles as they then stand.
#[derive(Clone, Debug)]
pub enum RoleAction {
    /// Make a role, "new role", and open it.
    Create,
    /// Copy a role, as its draft stands, as `name`, just below it, and
    /// open the copy.
    Duplicate {
        role: Box<RoleChange>,
        name: String,
    },
    Delete(String),
    /// The members holding a role; [`Event::RoleHolders`] follows.
    Members(String),
    /// Members whose names start with a text, for Add Members;
    /// [`Event::RoleCandidates`] follows.
    FindMembers(String),
    AddMembers {
        role: String,
        members: Vec<String>,
    },
    RemoveMember {
        role: String,
        member: String,
    },
}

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

/// This account's profile as its editor shows it, in a Discord server or
/// its main one: what it set, each empty where it goes by `fallback`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OwnProfile {
    /// The server nickname, or the display name.
    pub name: String,
    pub pronouns: String,
    pub bio: String,
    /// The addresses of its avatar and banner, when set; see
    /// [`DiscordCommand::Pictures`].
    pub avatar: Option<String>,
    pub banner: Option<String>,
    /// The main profile's banner colour; a server has none of its own.
    pub accent: Option<u32>,
    /// What shows where a field is empty: in a server, the main profile;
    /// in the main profile, the username and Discord's default avatar.
    pub fallback: Profile,
}

/// A picture of a profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfilePicture {
    Avatar,
    Banner,
}

/// A picture chosen for a profile: the file Discord takes, by its type and
/// bytes, and a preview at the size the editor shows it.
#[derive(Clone, Debug)]
pub struct PickedPicture {
    pub mime: &'static str,
    pub data: Arc<[u8]>,
    pub preview: Arc<Picture>,
}

/// What changes in this account's profile: each field that does, a
/// picture to `None` to go by [`OwnProfile::fallback`] again, as an empty
/// text does.
#[derive(Clone, Debug, Default)]
pub struct ProfileChange {
    /// The server nickname, or the display name.
    pub name: Option<String>,
    pub pronouns: Option<String>,
    pub bio: Option<String>,
    pub avatar: Option<Option<PickedPicture>>,
    pub banner: Option<Option<PickedPicture>>,
    /// The main profile's banner colour, `None` for Discord's default.
    pub accent: Option<Option<u32>>,
    /// The main profile's two theme colours, `None` for none.
    pub theme: Option<Option<[u32; 2]>>,
    /// The main profile's name style, `None` for none.
    pub name_style: Option<Option<NameStyle>>,
    /// The server whose tag the main profile wears, `None` for no tag.
    pub primary_server: Option<Option<String>>,
}

/// A change to how the Discord account stands with someone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelationshipChange {
    Unfriend,
    Block,
    Unblock,
    /// Discord hides an ignored user's messages and quiets their DMs, and
    /// doesn't tell them.
    Ignore,
    Unignore,
}

/// A change to a member of a Discord server, which their server's
/// permissions and role hierarchy allow; see
/// `Application::member_choices`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MemberChange {
    /// Their nickname in the server; empty resets it.
    Nickname(String),
    /// Give them a role, or take it away.
    Role {
        role: String,
        add: bool,
    },
    /// Time them out until then, in Unix milliseconds, or with none end
    /// their timeout. The reason goes to the server's audit log.
    Timeout {
        until_ms: Option<u64>,
        reason: String,
    },
    Kick {
        reason: String,
    },
    /// Ban them, deleting what they wrote in the last `delete_seconds`.
    Ban {
        delete_seconds: u32,
        reason: String,
    },
    /// Mute or deafen them in the server's voice channels, or undo it.
    ServerMute(bool),
    ServerDeafen(bool),
    /// Move them to another voice channel of the server, by its room id,
    /// or with none disconnect them from voice.
    Move(Option<String>),
}

/// How long a Discord DM, server, channel or category stays muted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Muting {
    Off,
    Minutes(u32),
    /// Until it's unmuted.
    Always,
}

/// Who carries out a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Route {
    Voice,
    Matrix,
    Discord,
    /// Every network, each for its own rooms.
    Every,
}

impl Command {
    /// Which network a command is for: the one whose room or account it
    /// names, or every network when it changes which room is open.
    pub(crate) fn route(&self) -> Route {
        let network = |room: &str| match Network::of(room) {
            Network::Discord => Route::Discord,
            Network::Matrix => Route::Matrix,
        };
        match self {
            Command::Voice(_) => Route::Voice,
            // Only Discord's videos and voice messages play for now.
            Command::Discord(_)
            | Command::Video(_)
            | Command::PauseVoiceMessage
            | Command::TuneVoiceMessage(_)
            | Command::Aside(_) => Route::Discord,
            Command::Open(_) | Command::CloseRoom | Command::FindPeople { .. } => Route::Every,
            Command::Send { room, .. }
            | Command::Edit { room, .. }
            | Command::React { room, .. }
            | Command::Reactors { room, .. }
            | Command::Vote { room, .. }
            | Command::SendPoll { room, .. }
            | Command::EndPoll { room, .. }
            | Command::Voters { room, .. }
            | Command::RemoveReactor { room, .. }
            | Command::Delete { room, .. }
            | Command::Pin { room, .. }
            | Command::SuppressEmbeds { room, .. }
            | Command::Retry { room, .. }
            | Command::Cancel { room, .. }
            | Command::SaveAttachment { room, .. }
            | Command::CopyAttachment { room, .. }
            | Command::ViewImage { room, .. }
            | Command::PlayVideo { room, .. }
            | Command::PlayVoiceMessage { room, .. }
            | Command::MoveVoiceMessage { room, .. }
            | Command::Typing { room, .. }
            | Command::MarkRead { room, .. }
            | Command::SaveDraft { room, .. }
            | Command::VisibleMessages { room, .. }
            | Command::Earlier(room)
            | Command::Later(room)
            | Command::Around { room, .. }
            | Command::Present(room) => network(room),
            // Forwarding doesn't cross networks; Discord says so.
            Command::Forward { room, target, .. } => match network(room) {
                Route::Matrix => network(target),
                route => route,
            },
            Command::StartDm { discord: true, .. } => Route::Discord,
            Command::StartDm { discord: false, .. } => Route::Matrix,
            // Signing out of a build without Matrix unlinks Discord instead.
            Command::Recover(_) | Command::RefreshTrust | Command::RetrySync | Command::Logout => {
                Route::Matrix
            }
        }
    }
}

/// What fell short of a forward to one conversation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ForwardFailure {
    /// The message wasn't forwarded there, and why.
    Forward(String),
    /// It was, but the message added to it wasn't sent, and why.
    Note(String),
}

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
    Discord(Arc<icebreak_discord::service::Snapshot>),
    /// The plugin system: a hook's answer or a plugin's state change from the
    /// bridge, or something a tap saw that a plugin subscribed to. It arrives
    /// by the same path as every other event, which is how a held send
    /// completes without anything polling for it.
    #[cfg(feature = "plugins")]
    Plugin(crate::application::plugins::News),
    /// How one Discord request made for a plugin met Discord's rate limits.
    #[cfg(feature = "plugins")]
    PluginRate {
        plugin: String,
        note: crate::plugins::rates::Note,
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
    SoundCatalog(Result<Arc<[crate::voice::SoundGroup]>, String>),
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
    PluginSlot(crate::plugins::slots::Output),
}

/// A Discord account linked on this device, as the account switcher lists it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiscordAccount {
    /// Discord's id for the account, or an id of Icebreak's own for a login
    /// that hasn't said whose it is yet.
    pub id: String,
    /// The account's username, which is empty until it has connected once.
    pub username: String,
    /// The name it shows, which is the username when it has none.
    pub name: String,
    /// The address of its picture, if it has one; see [`DiscordCommand::Pictures`].
    pub avatar: Option<String>,
}

impl DiscordAccount {
    /// What the switcher calls the account: its username, as Discord lists
    /// accounts, else its name. An account that hasn't said either yet is
    /// shown by its user id, and as "Account" when it hasn't even one, so a
    /// row is never blank.
    pub fn label(&self) -> &str {
        [self.username.as_str(), self.name.as_str()]
            .into_iter()
            .find(|label| !label.is_empty())
            .or_else(|| {
                Some(self.id.as_str())
                    .filter(|id| !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit()))
            })
            .unwrap_or("Account")
    }
}

/// A new message that should notify the person, by their notification settings on its
/// network.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Notification {
    /// The conversation it came in.
    pub room: String,
    pub author: String,
    /// Its author's id and the message's, as the timeline names it, for the
    /// plugins that gate notifications; empty where the network gives none.
    pub author_id: String,
    pub message: String,
    /// The message as plain text.
    pub body: String,
    /// The address of the author's picture; see [`DiscordCommand::Pictures`].
    pub avatar: Option<String>,
    /// It mentions this account, rather than notifying as any message there does.
    pub mention: bool,
    /// Sent @silent, which Discord's client tells of without a sound.
    pub silent: bool,
    /// The author of the message it replies to, by id and by name, for the
    /// plugins that gate notifications; empty for no reply.
    pub reply_author_id: String,
    pub reply_author: String,
}

/// A notification ready to show: its conversation, a title naming who wrote where, the
/// message, and the author's picture when Icebreak has it.
#[derive(Clone, Debug)]
pub struct Alert {
    pub room: String,
    pub title: String,
    pub body: String,
    pub picture: Option<Arc<Picture>>,
    /// A call ringing this account, rather than a message.
    pub call: bool,
    /// A message mentioning this account.
    pub mention: bool,
    /// It shows without its sound, as a plugin gating it asked.
    pub quiet: bool,
    /// Its sound at this share of its loudness, in percent, as a plugin
    /// gating it asked; none plays it as loud as the settings say.
    pub volume: Option<u8>,
    /// The plugin that sent it with `notify.send`, which a click on it may
    /// be for.
    pub plugin: Option<PluginAlert>,
}

/// A plugin's own notification: which plugin, and what a click on it does
/// when the plugin asked for one with a room or an id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginAlert {
    pub plugin: String,
    /// The click hands the plugin a `clicked` input with `id`, and opens
    /// `room` when it names one.
    pub click: bool,
    pub id: String,
    pub room: Option<String>,
    /// Its buttons, by id and words, as the system draws them; a press hands
    /// the plugin `clicked` with the button's id.
    pub buttons: Vec<(String, String)>,
    /// It is Icebreak's own notification about a message, carrying a gating
    /// plugin's buttons (`notification_pre_show`): a click on it opens its
    /// room as Icebreak's own does, and only a button's press is the plugin's.
    pub own: bool,
}
