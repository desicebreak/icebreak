use super::*;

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
    More(icebreak_plugin_types::MoreCall),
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
