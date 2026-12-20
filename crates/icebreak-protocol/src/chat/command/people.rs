//! What the UI asks about people: finding them, DMs and groups, friends,
//! notes, nicknames, profiles and member lists.

use super::*;

/// What the UI asks about people and the conversations with them.
#[derive(Clone)]
pub enum PeopleCommand {
    /// Look for people to start a DM with; each network answers with
    /// [`PeopleEvent::People`].
    FindPeople {
        query: String,
    },
    /// Open the DM with someone [`PeopleEvent::People`] found, starting it if there's none;
    /// [`PeopleEvent::DmStarted`] follows.
    StartDm {
        id: String,
        discord: bool,
    },
    /// Send a Discord user a friend request or accept theirs, or with
    /// `add` false, ignore theirs or cancel this account's.
    Friend {
        user: String,
        add: bool,
    },
    /// Send a friend request to whoever has this Discord username;
    /// [`PeopleEvent::FriendAdded`] follows.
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
    /// Fetch this account's note on a Discord user; [`PeopleEvent::Note`] follows.
    Note {
        user: String,
    },
    /// Set this account's note on a Discord user, or the nickname it gives a
    /// friend; empty clears it. [`PeopleEvent::PersonSaved`] follows.
    SetNote {
        user: String,
        note: String,
    },
    SetNickname {
        user: String,
        nickname: String,
    },
    /// Close a Discord DM; the DM list changes when Discord confirms it.
    CloseDm {
        room: String,
    },
    /// Accept a Discord message request, or ignore it.
    AnswerRequest {
        room: String,
        accept: bool,
    },
    /// Make a Discord group DM with these users, or with `room`, add them to
    /// that group; [`PeopleEvent::GroupChanged`] follows.
    AddToGroup {
        room: Option<String>,
        users: Vec<String>,
    },
    /// Read and shape a chosen group DM icon file off the UI thread;
    /// [`PeopleEvent::GroupIconRead`] follows.
    ReadGroupIcon(std::path::PathBuf),
    /// Rename a Discord group DM and/or change or remove its icon;
    /// [`PeopleEvent::GroupEdited`] follows.
    EditGroupDm {
        room: String,
        name: Option<String>,
        icon: Option<Option<PickedPicture>>,
    },
    /// Remove a member from a Discord group DM owned by this account;
    /// [`PeopleEvent::PersonSaved`] follows.
    RemoveFromGroup {
        room: String,
        user: String,
    },
    /// Transfer ownership of a Discord group DM to another member;
    /// [`PeopleEvent::PersonSaved`] follows.
    TransferGroupOwnership {
        room: String,
        user: String,
    },
    /// Leave a Discord group DM, by its room id, telling its other members
    /// or not; [`ServerEvent::Left`] follows, and its CHANNEL_DELETE takes it out
    /// of the DM list.
    LeaveGroup {
        room: String,
        silent: bool,
    },
    /// Change a member of a Discord server, by its server id; a nickname,
    /// a timeout, a kick or a ban answers with [`PeopleEvent::PersonSaved`], and
    /// a role with [`Event::Error`] when it fails.
    Member {
        server: String,
        user: String,
        change: MemberChange,
    },
    /// Fetch a Discord user's profile, as a member of a room's server or as
    /// the other person in a DM. It comes back as [`PeopleEvent::Profile`], and
    /// the effect it names as [`PeopleEvent::ProfileEffect`] when `effect` asks
    /// for it; without, the shop isn't asked what the effect is made of.
    /// Its frame comes with it, or as [`PeopleEvent::ProfileFrame`] the first time,
    /// when `frame` asks for it. The levels of its badges come as
    /// [`PeopleEvent::BadgeLevels`] when `badges` asks for them; without, they
    /// aren't asked for.
    Profile {
        room: String,
        user: String,
        effect: bool,
        frame: bool,
        badges: bool,
    },
    /// A Discord wishlist by its id; [`PeopleEvent::Wishlist`] follows.
    Wishlist {
        id: String,
    },
    /// Name the games and applications on someone's board, read-only;
    /// [`PeopleEvent::ProfileBoard`] follows.
    ProfileBoard {
        user: String,
        widgets: Vec<ProfileWidget>,
    },
    /// What someone did lately, read-only; [`PeopleEvent::ProfileRecent`] follows.
    ProfileRecent {
        user: String,
    },
    /// The addresses of someone's Rich Presence buttons, by the activity's
    /// session and application, read-only, as a click on one that came
    /// without its address asks; [`PeopleEvent::ActivityLinks`] follows.
    ActivityLinks {
        user: String,
        session: String,
        application: String,
    },
    /// Fetches the Activity panel's feed; [`PeopleEvent::ActivityFeed`] follows,
    /// and [`PeopleEvent::ActivityFeedDue`] when it's time to ask again.
    ActivityFeed,
    /// Who of these people a channel's Activity panel may show;
    /// [`PeopleEvent::ActivityPeople`] follows.
    ActivityPeople {
        room: String,
        users: Vec<Arc<str>>,
    },
    /// Says which rows of the open channel's member list are in view,
    /// `first` to `last` of its [`MemberRows`], so Discord sends those and
    /// the rows near them.
    MemberRows {
        room: String,
        first: usize,
        last: usize,
    },
    /// Look for the room's members whose names start with `query`, beyond those
    /// listed; they arrive as [`PeopleEvent::MemberMatches`]. Only Discord servers need it.
    SearchMembers {
        room: String,
        query: String,
    },
    /// The members of a Discord role in the room's server, as far as they're known;
    /// [`PeopleEvent::RoleMembers`] follows.
    RoleMembers {
        room: String,
        role: String,
    },
}

impl PeopleCommand {
    /// Which network carries it out: every network's search, the network a
    /// DM starts on, and Discord's for the rest.
    pub(super) fn route(&self) -> Route {
        match self {
            Self::FindPeople { .. } => Route::Every,
            Self::StartDm { discord: false, .. } => Route::Matrix,
            _ => Route::Discord,
        }
    }
}
