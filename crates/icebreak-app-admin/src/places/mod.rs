//! The menus of Discord servers, their categories and their channels: what
//! they offer beyond a conversation's menu, by what this account may do
//! there and how the server notifies it. A server's header opens the same
//! choices as its menu in the rail, in the order Discord's dropdown has.

use crate::prelude::*;
use crate::*;
use icebreak_app_state::state::places::{
    CHANNEL_NAME_LIMIT, CHANNEL_TOPIC_LIMIT, ChannelAsk, ChannelDialog, FIRST_INVITE, HEADER,
    INVITE_AGES, INVITE_USES, InviteDialog, LeaveDialog, SLOWMODES, ServerPrivacyDialog,
};
use icebreak_model::chat::ServerPrivacy;
use icebreak_model::chat::{ChannelKind, ChannelSettings, Permission, ServerNotifications};

mod channels;
mod helpers;
mod servers;

use helpers::PlacesHelpers;

pub use channels::PlacesChannelActions;
pub use servers::PlacesActions;
/// What the window asks of this area.
pub trait PlacesQueries {
    /// What the menu of a listed server, Discord category or conversation
    /// offers, in order; nothing for one Icebreak doesn't know. A Discord
    /// server's and its categories' menus offer what this account may do
    /// there, as Discord's do.
    fn menu_choices(&self, id: &str) -> Vec<MenuChoice>;
    /// What a Discord server's header opens: the choices of its menu that
    /// Discord's dropdown lists, in that order, so the two agree.
    fn header_choices(&self, server: &str) -> Vec<MenuChoice>;
    /// This account's effective privacy settings for a Discord server.
    fn server_privacy(&self, server: &str) -> ServerPrivacy;
    /// Whether this account may create a channel in a category, for the "+" on
    /// its heading.
    fn may_create_channel(&self, category: &str) -> bool;
    /// Whether Discord knows this room as a thread.
    fn is_thread(&self, room: &str) -> bool;
    /// Whether this thread belongs to a forum or media channel.
    fn is_forum_post(&self, room: &str) -> bool;
    /// The forum's available tags and the post's current selection.
    fn thread_tags(&self, room: &str) -> Option<(ForumInfo, Vec<String>)>;
    /// Whether this account follows a Discord thread, by its room id, where
    /// it may join or leave it now: nothing while archived or offline.
    fn thread_followed(&self, room: &str) -> Option<bool>;
    /// What a Discord thread header's More menu offers, by its room id, as
    /// Discord's does: the thread's menu, less marking it read.
    fn thread_more_choices(&self, room: &str) -> Vec<MenuChoice>;
    /// Whether this account pinned a Discord channel, by its room id, to
    /// the top of its server's channel list.
    fn channel_pinned(&self, room: &str) -> bool;
    /// The channel an invite from a Discord server's or channel's menu
    /// lands people in, by its room id: the channel itself, or for the
    /// server the open channel, else the first in Discord's order, as
    /// Discord's client picks; each only if this account may invite there.
    fn invite_channel(&self, place: &str) -> Option<String>;

    /// Puts Invite to server in someone's menu where Discord's has it,
    /// before how this account stands with them, when it lists a server.
    fn offer_invite(&self, user: &str, choices: &mut Vec<MenuChoice>);

    /// The Discord servers someone's Invite to server submenu lists, in the
    /// rail's order, as Discord's client lists them: those where this
    /// account may create invites, and has a channel to invite to, but not
    /// the server whose member they're shown as. Discord doesn't leave out
    /// other servers they're in. None for oneself, a bot, or someone
    /// blocked or ignored. Built when their menu opens.
    fn invite_servers(&self, user: &str) -> Vec<&ChatServer>;
}

impl PlacesQueries for Application {
    fn menu_choices(&self, id: &str) -> Vec<MenuChoice> {
        let listed = self.state.menu_choices(id);
        if self.state.preview {
            return listed;
        }
        if self.discord_server(id) {
            return self.discord_server_choices(id, &listed);
        }
        if self.state.is_folder(id) {
            return self.folder_choices(id, listed);
        }
        if self.is_thread(id) {
            return self.discord_channel_choices(id, &listed);
        }
        if self.state.is_category(id) {
            return self.category_choices(id, &listed);
        }
        if self.discord_channel(id) {
            return self.discord_channel_choices(id, &listed);
        }
        let mut listed = listed;
        // A one-to-one DM's menu, where its network has servers to invite to,
        // invites its person, and offers
        // the apps' user commands for them once the DM's index came.
        if let Some(person) = self.state.rooms.iter().find_map(|room| {
            (room.id == id
                && room.direct
                && !room.request
                && room
                    .network
                    .info()
                    .servers
                    .contains(ServerCapability::Invites))
            .then_some(room.person.as_deref())
            .flatten()
        }) {
            self.offer_invite(person, &mut listed);
            self.offer_apps(id, person, &mut listed);
        }
        listed
    }

    fn header_choices(&self, server: &str) -> Vec<MenuChoice> {
        if !self.discord_server(server) {
            return vec![];
        }
        let mut offered = self.menu_choices(server);
        // Every Discord server has boosts to show, while Discord is there.
        if self.state.discord_online {
            offered.push(MenuChoice::ServerBoost);
        }
        HEADER
            .into_iter()
            .filter(|choice| offered.contains(choice))
            .collect()
    }

    fn server_privacy(&self, server: &str) -> ServerPrivacy {
        #[cfg(feature = "discord")]
        {
            let Some(guild) = ids::split_server(server) else {
                return ServerPrivacy::default();
            };
            let Some(snapshot) = self.discord.as_deref() else {
                return ServerPrivacy::default();
            };
            let p = snapshot.privacy.for_server(guild);
            ServerPrivacy {
                direct_messages: p.direct_messages,
                message_requests: p.message_requests,
                activity_status: p.activity_status,
                activity_joining: p.activity_joining,
            }
        }
        #[cfg(not(feature = "discord"))]
        {
            let _ = server;
            ServerPrivacy::default()
        }
    }

    fn may_create_channel(&self, category: &str) -> bool {
        !category.is_empty()
            && !self.state.preview
            && self.state.is_category(category)
            && self.manages(category)
    }

    fn is_thread(&self, room: &str) -> bool {
        self.thread_state(room).is_some()
    }

    fn is_forum_post(&self, room: &str) -> bool {
        #[cfg(feature = "discord")]
        if let Some((server, Some(id), _)) = self.discord_place(room)
            && let Some(thread) = server
                .server
                .channel(id)
                .filter(|channel| channel.thread.is_some())
        {
            return server
                .parent(thread)
                .is_some_and(|parent| parent.forum.is_some());
        }
        let _ = room;
        false
    }

    fn thread_tags(&self, room: &str) -> Option<(ForumInfo, Vec<String>)> {
        #[cfg(feature = "discord")]
        {
            let (server, Some(id), _) = self.discord_place(room)? else {
                return None;
            };
            let channel = server.server.channel(id)?;
            let forum =
                self.forum_info(&discord::room_id(&server.id, channel.parent.as_deref()?))?;
            Some((forum, channel.thread.as_ref()?.tags.clone()))
        }
        #[cfg(not(feature = "discord"))]
        {
            let _ = room;
            None
        }
    }

    fn thread_followed(&self, room: &str) -> Option<bool> {
        let (joined, archived) = self.thread_state(room)?;
        (self.state.discord_online && !archived).then_some(joined)
    }

    fn thread_more_choices(&self, room: &str) -> Vec<MenuChoice> {
        let mut choices = self.menu_choices(room);
        choices.retain(|choice| *choice != MenuChoice::MarkRead);
        choices
    }

    fn channel_pinned(&self, room: &str) -> bool {
        self.state
            .servers
            .iter()
            .any(|server| server.pinned.iter().any(|pinned| pinned == room))
    }

    fn invite_channel(&self, place: &str) -> Option<String> {
        let invitable = |room: &str| {
            self.may(room, Permission::ViewChannel)
                && self.may(room, Permission::CreateInvite)
                && !self.state.is_category(room)
        };
        let server = self
            .state
            .servers
            .iter()
            .find(|server| server.discord && server.id == place);
        let Some(server) = server else {
            return invitable(place).then(|| place.to_owned());
        };
        self.state
            .selected
            .iter()
            .filter(|open| server.channels.contains(open))
            .chain(&server.channels)
            .find(|room| invitable(room))
            .cloned()
    }

    fn offer_invite(&self, user: &str, choices: &mut Vec<MenuChoice>) {
        if self.invite_servers(user).is_empty() {
            return;
        }
        let at = choices
            .iter()
            .position(|choice| {
                matches!(
                    choice,
                    MenuChoice::AddFriend
                        | MenuChoice::AcceptFriend
                        | MenuChoice::CancelFriendRequest
                        | MenuChoice::Unfriend
                        | MenuChoice::Ignore
                        | MenuChoice::Unignore
                        | MenuChoice::Block
                        | MenuChoice::Unblock
                        | MenuChoice::CopyId
                )
            })
            .unwrap_or(choices.len());
        choices.insert(at, MenuChoice::InviteToServer);
    }

    fn invite_servers(&self, user: &str) -> Vec<&ChatServer> {
        #[cfg(feature = "discord")]
        {
            let state = &self.state;
            let listed = |list: &[String]| list.iter().any(|listed| listed == user);
            let bot = self
                .discord
                .as_ref()
                .is_some_and(|snapshot| snapshot.names.read().is_bot(user));
            let person = !state.preview
                && state.discord_online
                && !user.starts_with('@')
                && state.relation(user) != Relation::Me
                && !bot
                && !state.is_blocked(user)
                && !listed(&state.discord_ignored);
            if !person {
                return vec![];
            }
            let shown_in = self
                .member_place(user)
                .and_then(ids::split_room)
                .map(|(guild, _)| guild);
            state
                .servers
                .iter()
                .map(Arc::as_ref)
                .filter(|server| server.discord && !server.unavailable)
                .filter(|server| ids::split_server(&server.id) != shown_in)
                .filter(|server| self.may(&server.id, Permission::CreateInvite))
                .filter(|server| self.person_invite_channel(&server.id).is_some())
                .collect()
        }
        #[cfg(not(feature = "discord"))]
        {
            let _ = user;
            vec![]
        }
    }
}
