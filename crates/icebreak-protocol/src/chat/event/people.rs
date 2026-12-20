//! What a network says of people: profiles, friends, notes, group DMs and
//! member lists.

use super::*;

/// What a network says of people, in answer to a [`PeopleCommand`] or as
/// they change.
pub enum PeopleEvent {
    /// A profile [`PeopleCommand::Profile`] asked for, or why Discord didn't give it.
    Profile {
        user: String,
        result: Result<Box<Profile>, String>,
    },
    /// The badges of a profile [`PeopleEvent::Profile`] brought, now with the levels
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
    /// described after [`PeopleEvent::Profile`] came.
    ProfileFrame {
        user: String,
        frame: Arc<[ProfileFrameLayer]>,
    },
    /// The Activity panel's feed, in Discord's order; empty if it can't be had.
    ActivityFeed(Arc<[FeedEntry]>),
    /// It's time to ask for the Activity panel's feed again.
    ActivityFeedDue,
    /// The answer to [`PeopleCommand::ActivityPeople`].
    ActivityPeople {
        room: String,
        people: Arc<[FeedPerson]>,
    },
    /// The wishlist [`PeopleCommand::Wishlist`] asked for, as it turned out.
    Wishlist { id: String, wishlist: Wishlist },
    /// The board [`PeopleCommand::ProfileBoard`] named, with what Discord
    /// didn't say left as it was.
    ProfileBoard {
        user: String,
        widgets: Vec<ProfileWidget>,
    },
    /// What [`PeopleCommand::ProfileRecent`] found; nothing if Discord didn't say.
    ProfileRecent {
        user: String,
        recent: Vec<RecentActivity>,
    },
    /// The addresses [`PeopleCommand::ActivityLinks`] asked for of `user`'s
    /// activity in `session` of `application`, in the buttons' order (none
    /// for a button Discord gave none), or why they didn't come.
    ActivityLinks {
        user: String,
        session: String,
        application: String,
        result: Result<Vec<Option<String>>, String>,
    },
    /// The profile Icebreak kept of someone [`PeopleCommand::Profile`] asked
    /// for, to show until [`PeopleEvent::Profile`] comes.
    KeptProfile { user: String, profile: Box<Profile> },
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
    /// The DM [`PeopleCommand::StartDm`] asked for, by room id, or why it couldn't start.
    DmStarted(Result<String, String>),
    /// Whether [`PeopleCommand::AddFriend`]'s request went: to whom, or why not.
    FriendAdded(Result<String, String>),
    /// [`PeopleCommand::Note`]'s note, empty for none, or why it didn't come.
    Note {
        user: String,
        result: Result<String, String>,
    },
    /// Whether [`PeopleCommand::SetNote`] or [`PeopleCommand::SetNickname`]
    /// saved it, or why not.
    PersonSaved(Result<(), String>),
    /// The group [`PeopleCommand::AddToGroup`] made or added to, by room id,
    /// or why it couldn't.
    GroupChanged(Result<String, String>),
    /// The chosen group DM icon read by [`PeopleCommand::ReadGroupIcon`].
    GroupIconRead(Result<PickedPicture, String>),
    /// Whether [`PeopleCommand::EditGroupDm`] saved the group DM's name/icon.
    GroupEdited(Result<(), String>),
    /// Members whose names start with `query`, for mentioning.
    MemberMatches {
        room: String,
        query: String,
        members: Vec<ChatMember>,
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
}
