//! What a Discord server's Access, AutoMod and Community settings show and
//! change.

/// How people join a server, its age restriction and its rules, as Access
/// shows them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerAccess {
    pub join: JoinWay,
    /// A Community server, which Server Discovery takes.
    pub community: bool,
    pub age_restricted: bool,
    /// Members must agree to the rules before they may talk.
    pub rules_on: bool,
    pub rules: Vec<String>,
    /// What Server Discovery still asks of the server. None when it wasn't
    /// asked: only for a Community server that isn't in it yet.
    pub unmet: Option<Vec<DiscoveryNeed>>,
}

/// How people join a server.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum JoinWay {
    #[default]
    Invite,
    /// They send an application, which a moderator approves.
    Apply,
    /// Through Server Discovery.
    Discoverable,
}

/// Something Server Discovery asks of a server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiscoveryNeed {
    /// At least this many members.
    Members(u64),
    /// At least this many days old.
    Age(u64),
    /// Moderators need two-factor authentication.
    Mfa,
    RulesChannel,
    /// Discord's Trust & Safety has nothing against it.
    SafeEnvironment,
    /// No disallowed words in its name, description or channels.
    Words,
    /// Enough activity, or Discord is still measuring it.
    Activity,
}

/// What saving Access changes: each field that does.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AccessChange {
    /// From, then to.
    pub join: Option<(JoinWay, JoinWay)>,
    pub age_restricted: Option<bool>,
    /// Whether members must agree to the rules, and the rules.
    pub rules: Option<(bool, Vec<String>)>,
}

/// What an AutoMod rule looks for: Discord's `trigger_type`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AutoModTrigger {
    #[default]
    Words,
    Spam,
    /// Discord's own lists of words.
    Flagged,
    Mentions,
    /// Members' names and profiles.
    Profile,
    /// One this version doesn't know.
    Other(u8),
}

impl AutoModTrigger {
    pub fn from_discord(value: u8) -> Self {
        match value {
            1 => Self::Words,
            3 => Self::Spam,
            4 => Self::Flagged,
            5 => Self::Mentions,
            6 => Self::Profile,
            other => Self::Other(other),
        }
    }

    pub fn to_discord(self) -> u8 {
        match self {
            Self::Words => 1,
            Self::Spam => 3,
            Self::Flagged => 4,
            Self::Mentions => 5,
            Self::Profile => 6,
            Self::Other(value) => value,
        }
    }
}

/// An AutoMod rule.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AutoModRule {
    /// Empty for one Discord doesn't have yet.
    pub id: String,
    pub name: String,
    pub trigger: AutoModTrigger,
    pub enabled: bool,
    pub words: Vec<String>,
    /// Rust's regular expressions, as Discord takes them.
    pub patterns: Vec<String>,
    /// Words let through.
    pub allowed: Vec<String>,
    /// Discord's lists: 1 profanity, 2 sexual content, 3 slurs.
    pub presets: Vec<u8>,
    /// How many people and roles a message may mention.
    pub mention_limit: u32,
    /// Discord also watches for raids of mentions.
    pub mention_raids: bool,
    pub block: bool,
    /// What the author of a blocked message is told; empty for Discord's
    /// own words.
    pub block_message: String,
    /// The channel alerts go to, by its Discord id.
    pub alert: Option<String>,
    /// For how many seconds the member is timed out.
    pub timeout: Option<u32>,
    pub exempt_roles: Vec<String>,
    pub exempt_channels: Vec<String>,
}

/// A server's Community settings.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerCommunity {
    pub on: bool,
    /// By their Discord ids.
    pub rules_channel: Option<String>,
    pub updates_channel: Option<String>,
    pub safety_channel: Option<String>,
    /// Such as `en-US`.
    pub locale: String,
    pub description: String,
    /// What enabling Community raises: the verification level and whose
    /// images are filtered.
    pub verification_level: u8,
    pub content_filter: u8,
    pub default_notifications: u8,
}

/// What a change to Community sends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommunityChange {
    Enable {
        /// A channel by its Discord id, or `None` to have Discord make one.
        rules_channel: Option<String>,
        updates_channel: Option<String>,
        /// Notify members of mentions only.
        mentions_only: bool,
    },
    Disable,
    /// Each field that changes.
    Save {
        rules_channel: Option<String>,
        updates_channel: Option<String>,
        safety_channel: Option<Option<String>>,
        locale: Option<String>,
        description: Option<String>,
    },
}
