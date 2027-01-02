//! What Members in a server's settings filters by, and does to several
//! members at once.

use super::GuildSettings;

/// Members' column filters, as Discord's member search takes them; each
/// empty one lets everyone through.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MembersFilter {
    /// Joined the server within this many days.
    pub joined_days: Option<u16>,
    /// Joined Discord within this many days.
    pub created_days: Option<u16>,
    /// Joined in any of these ways: Discord's `join_source_type`s.
    pub sources: Vec<u8>,
    /// Holds any of these roles, by id.
    pub roles: Vec<String>,
    /// Shows any of these signals.
    pub signals: Vec<MemberSignal>,
    /// Joined with any of these invites, by code.
    pub invites: Vec<String>,
    /// Left and came back.
    pub rejoined: bool,
    /// Hasn't passed the server's member verification.
    pub pending: bool,
}

impl MembersFilter {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// A safety signal Discord's search finds members by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemberSignal {
    UnusualDms,
    TimedOut,
    Spammer,
    Quarantined,
}

/// Who Prune kicks: members not seen for `days`, 1 to 30, without a role or
/// with only some of `roles`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PruneQuery {
    pub days: u8,
    pub roles: Vec<String>,
}

/// What Members does to several members, or to the page itself;
/// [`super::ServerEvent::MembersDone`] follows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MembersAction {
    /// How many a prune would kick.
    PruneCount(PruneQuery),
    Prune(PruneQuery),
    /// Ban these, deleting what they wrote in the last so many seconds.
    Ban {
        users: Vec<String>,
        delete_seconds: u32,
        reason: String,
    },
    GiveRole {
        role: String,
        users: Vec<String>,
    },
    /// Whether Discord lists Members over the server's channels.
    ShowInChannels(bool),
}

/// What a [`MembersAction`] came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MembersOutcome {
    /// How many a prune would kick, or kicked when Discord says.
    Pruned(Option<u64>),
    Done,
    /// The server's settings as they now stand.
    Settings(Box<GuildSettings>),
}
