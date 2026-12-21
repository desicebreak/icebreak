//! Moving between servers, DMs and rooms, and starting DMs.
//! (the behaviour is in the conversation area; this file holds the types)
use icebreak_model::capability::Capability;

use super::*;
use icebreak_model::chat::Muting;

/// What a conversation's or server's menu offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuChoice {
    MarkRead,
    JoinVoice,
    /// A voice channel's chat, without joining it.
    OpenChat,
    /// The other person's profile, in a one-to-one DM.
    Profile,
    /// Open the DM with someone, starting it if need be.
    Message,
    /// Send someone a Discord friend request, accept theirs, or cancel
    /// this account's.
    AddFriend,
    AcceptFriend,
    CancelFriendRequest,
    /// Keep a DM at the top of the DM list on this device, or stop.
    Pin,
    Unpin,
    AddFavorite,
    RemoveFavorite,
    /// Start a DM's call, or join the one going on.
    Call,
    /// Write this account's note on a Discord DM's other person, or the
    /// nickname it gives them as a friend.
    AddNote,
    AddNickname,
    EditNickname,
    /// Close a one-to-one Discord DM.
    CloseDm,
    /// Leave a Discord group DM, asking first.
    LeaveGroup,
    /// Rename a Discord group DM or change its icon, in Discord's Edit
    /// Group dialog.
    EditGroup,
    /// Send someone an invite to one of this account's Discord servers, in
    /// a submenu of them; see `places.rs`.
    InviteToServer,
    Unfriend,
    Ignore,
    Unignore,
    Block,
    Unblock,
    /// Mute a Discord DM for one of [`MUTE_TIMES`], or unmute it.
    Mute,
    Unmute,
    /// Run an app's user command on them, from a submenu of those the open
    /// room's command index offers; see `commands.rs`.
    Apps,
    /// Copy a link to it that its network's apps open.
    CopyLink,
    /// Copy its id as its network knows it.
    CopyId,
    // A Discord server member's; see `members.rs`.
    /// Mention them in the open channel's composer.
    Mention,
    /// Change their nickname in the server, or this account's own.
    ServerNickname,
    /// Give them roles or take them away, in a submenu of the server's.
    Roles,
    Timeout,
    RemoveTimeout,
    Kick,
    Ban,
    /// Give the server to them, from Members in its settings.
    TransferOwnership,
    /// Take a member out of the open Discord group DM this account owns.
    RemoveFromGroup,
    /// Make another member of the open Discord group DM this account owns
    /// its owner, Discord's Make Group Owner.
    TransferGroupOwnership,
    // A member's in a voice channel, as its menu there offers them.
    /// Mute someone for this account alone, as a box to tick.
    LocalMute,
    /// Mute just the audio of a stream this account is watching.
    StreamMute,
    /// Mute the soundboard sounds someone plays, for this account alone,
    /// as a box to tick.
    SoundboardMute,
    /// Disable receiving someone's camera video for this account alone,
    /// as a box to tick.
    DisableVideo,
    /// This account's own mute and deafen in the call it's in here.
    SelfMute,
    SelfDeafen,
    /// Move them to another voice channel, in a submenu of those.
    MoveTo,
    /// Mute or deafen them for everyone, as boxes to tick, or take them
    /// out of voice.
    ServerMute,
    ServerDeafen,
    Disconnect,
    // A Discord server channel's or category's notifications: muting it for
    // one of [`MUTE_TIMES`], or unmuting it, and which of its messages notify.
    ChannelMute,
    ChannelNotifications,
    // A Discord server's, category's and channel's own; see `places`.
    /// Mute a Discord server for one of [`MUTE_TIMES`], or unmute it.
    MuteServer,
    UnmuteServer,
    /// A Discord server's notification level and its switches, in a submenu.
    ServerNotifications,
    /// Open a Discord server's privacy settings (DMs, message requests,
    /// activity status, activity joining).
    ServerPrivacy,
    /// A box to tick that keeps a Discord server's muted channels out of
    /// its channel list.
    HideMuted,
    /// Mute every server of a rail folder for one of [`MUTE_TIMES`], or
    /// unmute them all once they all are; their level and switches, in a
    /// submenu.
    MuteFolder,
    UnmuteFolder,
    FolderNotifications,
    /// Make an invite link to a Discord server or channel.
    Invite,
    /// Pin a Discord server's channel to the top of its channel list, for
    /// this account wherever it signs in, or unpin it.
    PinChannel,
    UnpinChannel,
    /// Add a Discord server's channel or category to its channel list, or
    /// remove it, while the list shows only those this account follows;
    /// or stop following the category a channel is followed through.
    AddToChannelList,
    RemoveFromChannelList,
    UnfollowCategory,
    /// Show every channel of a Discord server, or only those this account
    /// follows; a checkbox.
    ShowAllChannels,
    /// Make a channel in a Discord server, or one like a channel in its
    /// category; make a category.
    CreateChannel,
    CreateCategory,
    /// Change a Discord channel or category, copy a channel, or delete one.
    EditChannel,
    DuplicateChannel,
    DeleteChannel,
    /// Leave a Discord server this account doesn't own.
    LeaveServer,
    /// Join a Discord thread this account isn't in, or leave one it is.
    JoinThread,
    LeaveThread,
    EditThread,
    EditThreadTags,
    CloseThread,
    ReopenThread,
    ExpandThread,
    SearchThread,
    ThreadPins,
    /// Change this account's nickname in a Discord server, through a
    /// member's nickname dialog.
    EditServerProfile,
    /// Open a Discord server's settings, to the pages this account may
    /// change.
    ServerSettings,
    /// Show a Discord server's boosts, as its Server Boosts row does; first
    /// in its header's dropdown, as in Discord's client.
    ServerBoost,
}

/// How long [`MenuChoice::Mute`] mutes for, as Discord's client offers.
pub const MUTE_TIMES: [Muting; 6] = [
    Muting::Minutes(15),
    Muting::Minutes(60),
    Muting::Minutes(3 * 60),
    Muting::Minutes(8 * 60),
    Muting::Minutes(24 * 60),
    Muting::Always,
];

impl AppState {
    /// What the menu of a listed server or conversation offers, in order;
    /// nothing for one that isn't listed.
    pub fn menu_choices(&self, id: &str) -> Vec<MenuChoice> {
        if self.servers.iter().any(|server| server.id == id) {
            self.server_choices(id)
        } else if self.is_folder(id) {
            self.folder_choices()
        } else if self.is_category(id) {
            self.notification_choices()
        } else {
            self.room_choices(id)
        }
    }

    /// Whether an id names a category of a listed Discord server: a room id
    /// in the server that names none of its rooms. Only a category's heading
    /// asks for a menu by one.
    pub fn is_category(&self, id: &str) -> bool {
        ids::split_room(id).is_some_and(|(guild, _)| {
            guild != ids::DM
                && self
                    .servers
                    .iter()
                    .any(|server| ids::split_server(&server.id) == Some(guild))
                && !self.rooms.iter().any(|room| room.id == id)
        })
    }

    /// A Discord server channel's or category's notification choices.
    pub fn notification_choices(&self) -> Vec<MenuChoice> {
        if self.preview || self.discord().user.is_none() {
            return vec![];
        }
        vec![MenuChoice::ChannelMute, MenuChoice::ChannelNotifications]
    }

    /// What someone's menu offers, by Discord user id or Matrix ID: their
    /// profile when Icebreak knows them, a DM, Discord friendship and
    /// blocking, never for this account; in their DM, what the DM's menu
    /// offers.
    pub fn person_choices(&self, user: &str) -> Vec<MenuChoice> {
        // In their own DM, someone's menu is the DM's, less what's about it
        // as a conversation in the list; its ID is theirs.
        if let Some(dm) = self
            .selected_room()
            .filter(|room| room.direct && room.person.as_deref() == Some(user))
        {
            let mut choices = self.room_choices(&dm.id);
            choices.retain(|choice| !matches!(choice, MenuChoice::MarkRead | MenuChoice::CopyLink));
            return choices;
        }
        let me = self.discord().user.as_deref() == Some(user)
            || self.primary().signed_in.as_deref() == Some(user);
        let mut choices = vec![];
        // A profile comes from a conversation: the open one, or a friend's DM.
        let listed = self.selected_room().is_some() && self.person(user).is_some();
        let friend = self
            .discord()
            .friends
            .iter()
            .any(|friend| friend.id == user)
            && (self.selected.is_some() || self.dm_with(user).is_some());
        if listed || friend {
            choices.push(MenuChoice::Profile);
        }
        if !me && self.can_message(user) {
            choices.push(MenuChoice::Message);
        }
        // Matrix IDs start with `@`; Discord user ids are numbers.
        if !me && !self.preview && !user.starts_with('@') && self.discord().user.is_some() {
            let blocked = self.is_blocked(user);
            match self.relation(user) {
                // Discord takes no request to someone blocked.
                Relation::Stranger if !blocked => choices.push(MenuChoice::AddFriend),
                Relation::Incoming => choices.push(MenuChoice::AcceptFriend),
                Relation::Outgoing => choices.push(MenuChoice::CancelFriendRequest),
                Relation::Stranger | Relation::Friend | Relation::Me | Relation::Bot => {}
            }
            // As a profile's More menu offers it in Discord's client.
            choices.push(if blocked {
                MenuChoice::Unblock
            } else {
                MenuChoice::Block
            });
        }
        if !self.preview {
            choices.push(MenuChoice::CopyId);
        }
        choices
    }

    /// Whether Icebreak can open a DM with someone: one that's listed, or a new
    /// one with a Discord friend, a member of the open Discord server's
    /// channel, or a Matrix user.
    pub fn can_message(&self, user: &str) -> bool {
        self.dm_with(user).is_some()
            || (!self.preview
                && (user.starts_with('@')
                    || self
                        .discord()
                        .friend_ids
                        .iter()
                        .any(|friend| friend == user)
                    || (self.discord().user.is_some()
                        && self.discord_server_open()
                        && self.person(user).is_some())))
    }

    /// Whether the open conversation is a Discord server's channel.
    pub fn discord_server_open(&self) -> bool {
        self.selected
            .as_deref()
            .and_then(ids::split_room)
            .is_some_and(|(guild, _)| guild != ids::DM)
    }

    /// The listed one-to-one DM with someone.
    pub fn dm_with(&self, user: &str) -> Option<&ChatRoom> {
        self.rooms
            .iter()
            .map(Arc::as_ref)
            .find(|room| room.direct && room.person.as_deref() == Some(user))
    }

    /// What a listed conversation's menu offers. The preview's rooms have no
    /// network to read them on or link to.
    pub fn room_choices(&self, id: &str) -> Vec<MenuChoice> {
        let Some(room) = self.rooms.iter().find(|room| room.id == id) else {
            return vec![];
        };
        let mut choices = vec![];
        if !self.preview && unread(room) {
            choices.push(MenuChoice::MarkRead);
        }
        let connected = self.voice.active() && self.voice.room.as_deref() == Some(id);
        if room.voice && !connected && self.can_join_voice(id) {
            choices.push(MenuChoice::JoinVoice);
        }
        if room.voice_chat() {
            choices.push(MenuChoice::OpenChat);
        }
        if room.person.is_some() {
            choices.push(MenuChoice::Profile);
        }
        if room.direct && !room.request && !self.preview {
            choices.push(if self.pinned.contains(&room.id) {
                MenuChoice::Unpin
            } else {
                MenuChoice::Pin
            });
        }
        // Adding to Favorites comes early and taking it off near the end, as
        // in Discord's menus.
        let favorite = (room.capabilities.contains(Capability::Favorites)
            && !room.locked
            && !room.request
            && !self.preview
            && self.discord().online)
            .then(|| self.is_channel_favorite(id));
        if favorite == Some(false) {
            choices.push(MenuChoice::AddFavorite);
        }
        if room.direct && !connected && self.can_join_voice(id) {
            choices.push(MenuChoice::Call);
        }
        let discord = room
            .network
            .info()
            .accounts
            .contains(AccountCapability::Friends)
            && room.direct
            && !self.preview
            && self.discord().user.is_some();
        if discord && let Some(person) = &room.person {
            choices.push(MenuChoice::AddNote);
            let friend = self
                .discord()
                .friends
                .iter()
                .find(|friend| &friend.id == person);
            match friend.map(|friend| friend.nickname.is_some()) {
                Some(false) => choices.push(MenuChoice::AddNickname),
                Some(true) => choices.push(MenuChoice::EditNickname),
                None => {}
            }
            if !room.request {
                choices.push(MenuChoice::CloseDm);
            }
            choices.extend(self.relationship_choices(person));
        }
        // Before muting, as in Discord's group menu; Discord edits a group
        // only while connected.
        if discord
            && room.person.is_none()
            && !room.request
            && room.capabilities.contains(Capability::GroupDms)
            && self.discord().online
        {
            choices.push(MenuChoice::EditGroup);
        }
        if discord && !room.request {
            choices.push(if room.muted {
                MenuChoice::Unmute
            } else {
                MenuChoice::Mute
            });
        }
        // After muting, as in Discord's menu; Discord takes it only while
        // connected.
        if discord && room.person.is_none() && !room.request && self.discord().online {
            choices.push(MenuChoice::LeaveGroup);
        }
        // A thread's notifications are its own, which Icebreak doesn't change yet.
        if room.capabilities.contains(Capability::Notifications)
            && !room.direct
            && !room.voice
            && !room.locked
            && room.parent.is_none()
        {
            choices.extend(self.notification_choices());
        }
        if favorite == Some(true) {
            choices.push(MenuChoice::RemoveFavorite);
        }
        if !self.preview {
            choices.extend([MenuChoice::CopyLink, MenuChoice::CopyId]);
        }
        choices
    }

    /// How a DM's or a server member's menu changes how this Discord
    /// account stands with someone: friendship, ignoring and blocking.
    pub fn relationship_choices(&self, person: &str) -> Vec<MenuChoice> {
        let has = |list: &[String]| list.iter().any(|listed| listed == person);
        let blocked = self.is_blocked(person);
        let friendship = match self.relation(person) {
            Relation::Friend => Some(MenuChoice::Unfriend),
            // Discord takes no request to someone blocked.
            Relation::Stranger if !blocked => Some(MenuChoice::AddFriend),
            Relation::Incoming => Some(MenuChoice::AcceptFriend),
            Relation::Outgoing => Some(MenuChoice::CancelFriendRequest),
            Relation::Stranger | Relation::Me | Relation::Bot => None,
        };
        let ignore = if has(&self.discord().ignored) {
            MenuChoice::Unignore
        } else {
            MenuChoice::Ignore
        };
        let block = if blocked {
            MenuChoice::Unblock
        } else {
            MenuChoice::Block
        };
        friendship.into_iter().chain([ignore, block]).collect()
    }

    /// What a listed server's menu offers.
    pub fn server_choices(&self, id: &str) -> Vec<MenuChoice> {
        let mut choices = vec![];
        if self.preview {
            return choices;
        }
        if self.unread_channels(id).next().is_some() {
            choices.push(MenuChoice::MarkRead);
        }
        choices.extend([MenuChoice::CopyLink, MenuChoice::CopyId]);
        choices
    }

    /// Whether an id names a folder of servers on the rail.
    pub fn is_folder(&self, id: &str) -> bool {
        self.folder_servers(id).next().is_some()
    }

    /// The servers in a rail folder, in the rail's order.
    pub fn folder_servers(&self, id: &str) -> impl Iterator<Item = &ChatServer> {
        self.servers
            .iter()
            .map(Arc::as_ref)
            .filter(move |server| server.folder.as_ref().is_some_and(|folder| folder.id == id))
    }

    /// What a rail folder's menu offers: marking its servers read, always,
    /// as Discord's does; [`Self::folder_unread`] says whether it does
    /// anything, and the menu greys it when not.
    pub fn folder_choices(&self) -> Vec<MenuChoice> {
        if self.preview {
            vec![]
        } else {
            vec![MenuChoice::MarkRead]
        }
    }

    /// Whether any server of a rail folder has messages to read.
    pub fn folder_unread(&self, id: &str) -> bool {
        self.unread_in_folder(id).next().is_some()
    }

    /// The channels of a folder's servers with messages to read.
    pub fn unread_in_folder(&self, id: &str) -> impl Iterator<Item = &ChatRoom> {
        self.folder_servers(id)
            .flat_map(|server| self.unread_channels(&server.id))
    }

    /// The server's channels with messages to read.
    pub fn unread_channels(&self, id: &str) -> impl Iterator<Item = &ChatRoom> {
        let channels = self
            .servers
            .iter()
            .find(|server| server.id == id)
            .map(|server| server.channels.as_slice())
            .unwrap_or_default();
        self.rooms
            .iter()
            .map(Arc::as_ref)
            .filter(move |room| channels.contains(&room.id) && unread(room))
    }
}

pub fn unread(room: &ChatRoom) -> bool {
    room.unread > 0 || room.mentions > 0
}

/// A link to a room or server that its network's apps open: Discord's own,
/// or matrix.to's, through the server a Matrix id names when it names one.
pub fn network_link(id: &str) -> String {
    match Network::Discord
        .info()
        .prefix
        .and_then(|prefix| id.strip_prefix(prefix))
    {
        Some(discord) => format!(
            "https://discord.com/channels/{}",
            discord.replacen(':', "/", 1)
        ),
        None => match id.split_once(':') {
            Some((_, server)) => format!("https://matrix.to/#/{id}?via={server}"),
            None => format!("https://matrix.to/#/{id}"),
        },
    }
}

/// A room's or server's id as its network knows it: a Discord channel's or
/// server's, or a Matrix room's or Space's.
pub fn network_id(id: &str) -> &str {
    match Network::Discord
        .info()
        .prefix
        .and_then(|prefix| id.strip_prefix(prefix))
    {
        Some(discord) => discord.rsplit(':').next().unwrap_or(discord),
        None => id,
    }
}
