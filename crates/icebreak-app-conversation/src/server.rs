//! What this account may do in a Discord server, and how the server notifies
//! it: what server, channel and member menus ask before offering a choice.
//! Each looks at the server the latest snapshot shares, rather than copying
//! roles and settings into every room or member.

use crate::*;
use icebreak_model::chat::{
    NotificationChange, Notifications, Permission, ServerNotifications, ServerPreview, ServerRole,
    TagServerAnswer,
};
use icebreak_protocol::chat::{RoomCommand, ServerCommand};

/// What the window asks of this area.
pub trait ServerQueries {
    /// The user id of the owner of the Discord server a place is in, when
    /// it's known.
    fn server_owner(&self, place: &str) -> Option<String>;
    /// A Discord server's roles, highest first, without @everyone; empty for
    /// a place that isn't one, or a server whose roles aren't known.
    fn server_roles(&self, place: &str) -> Vec<ServerRole>;
    /// Whether this account may do what `permission` names in a server, by
    /// its server id, or in a room or category of it, by its room id: the
    /// bit of the set its network worked out; see
    /// [`icebreak_app_state::state::AppState::may`].
    fn may(&self, place: &str, permission: Permission) -> bool;
    /// Whether this account may do what `permission` names in the server a
    /// place is in, whatever that room's own overwrites say, as Discord's
    /// member menu asks for Manage Roles.
    fn may_in_server(&self, place: &str, permission: Permission) -> bool;
    /// Whether this account outranks `user`, holding `roles`, in the Discord
    /// server a place names, as kicking, banning, timing out, renaming or
    /// changing the roles of someone requires.
    fn outranks(&self, place: &str, user: &str, roles: &[String]) -> bool;
    /// The boost level of the Discord server a place names: 0 to 3.
    fn premium_tier(&self, place: &str) -> u8;
    /// Whether this account may give `role` to someone, or take it, in the
    /// Discord server a place names.
    fn may_grant(&self, place: &str, role: &str) -> bool;
    /// How a Discord server, by its server id, or a channel or category in
    /// it, by its room id, notifies this account.
    fn notifications(&self, place: &str) -> Option<Notifications>;
    /// The room id of the category a Discord channel, by its room id, is
    /// listed under, for the menu of the category's heading.
    fn category_of(&self, room: &str) -> Option<String>;
    /// How a Discord server notifies this account, with its switches.
    fn server_notifications(&self, server: &str) -> Option<ServerNotifications>;

    /// A Discord server's categories this account may see, in Discord's
    /// order; none for any other server.
    fn categories(&self, server: &str) -> Vec<ListedCategory>;

    /// Whether this account is in a Discord thread, and whether it's
    /// archived; none for a room that isn't a thread.
    fn thread_state(&self, room: &str) -> Option<(bool, bool)>;

    /// The room ids of a Discord category's listed channels with messages to read.
    fn unread_in_category(&self, id: &str) -> Vec<String>;
}

#[doc(hidden)]
pub trait ServerActions {
    /// Whether the open room lets this account use another server's emoji or
    /// stickers, as `permission` names them: anywhere outside a server, as a
    /// DM is, and in a server's channel as its roles and overwrites say,
    /// which Discord's client asks even of Nitro. Until the server's roles
    /// are known, it may.
    fn may_use_external(&self, permission: Permission) -> bool;
    /// Whether `room` lets this account use another server's emoji or stickers.
    fn may_use_external_in(&self, room: Option<&str>, permission: Permission) -> bool;
    /// Asks Discord to change a server's, channel's or category's
    /// notification settings; snapshots show it once Discord confirms it.
    /// A server's own switches change only for a server, and only while
    /// Discord is connected. A rail folder, by its id, changes all its
    /// servers at once.
    fn change_notifications(&self, place: String, change: NotificationChange) -> Vec<Effect>;
    /// Asks Discord what a server's card shows, for the card an emoji of it
    /// opens: how many of its members are online, and whether Discover lists
    /// it. A server's answer stands, so a card opened again asks nothing.
    fn preview_server(&self, server: String) -> Vec<Effect>;
    /// Keeps what Discord said a server's card shows, for the cards that open
    /// again, or says it didn't answer.
    fn show_server_preview(&mut self, server: String, result: Result<ServerPreview, String>);
    /// Asks Discord for the profile of the server a tag is from, for the
    /// tag's card, which loads until it answers; opened again after a
    /// failure, it tries again. Discord's service answers from what it
    /// fetched in the last minute, so a card opened again soon asks Discord
    /// nothing.
    fn open_server_tag(&mut self, server: String) -> Vec<Effect>;
    /// Keeps what Discord said of a tag's server, for its card. A failure
    /// leaves what an earlier answer for the same server said.
    fn show_tag_server(&mut self, server: String, result: TagServerAnswer);
}

impl ServerQueries for Application {
    fn server_owner(&self, place: &str) -> Option<String> {
        // A group DM's creator is whom its member list crowns, as Discord's
        // does.
        let directory = self.state.directory_of(place);
        match directory.server_info(place) {
            Some(info) => info.owner,
            None => directory.group_owner(place),
        }
    }

    fn server_roles(&self, place: &str) -> Vec<ServerRole> {
        self.state.directory_of(place).server_roles(place)
    }

    fn may(&self, place: &str, permission: Permission) -> bool {
        self.state.may(place, permission)
    }

    fn may_in_server(&self, place: &str, permission: Permission) -> bool {
        self.state
            .may(ids::server_of(place).unwrap_or(place), permission)
    }

    fn outranks(&self, place: &str, user: &str, roles: &[String]) -> bool {
        self.state.directory_of(place).outranks(place, user, roles)
    }

    fn premium_tier(&self, place: &str) -> u8 {
        self.state
            .directory_of(place)
            .server_info(place)
            .map_or(0, |info| info.premium_tier)
    }

    fn may_grant(&self, place: &str, role: &str) -> bool {
        self.state.directory_of(place).may_grant(place, role)
    }

    fn notifications(&self, place: &str) -> Option<Notifications> {
        self.state.directory_of(place).notifications(place)
    }

    fn category_of(&self, room: &str) -> Option<String> {
        self.state.directory_of(room).category_of(room)
    }

    fn server_notifications(&self, server: &str) -> Option<ServerNotifications> {
        self.state.directory_of(server).server_notifications(server)
    }

    fn categories(&self, server: &str) -> Vec<ListedCategory> {
        self.state.directory_of(server).categories(server)
    }

    fn thread_state(&self, room: &str) -> Option<(bool, bool)> {
        self.state.directory_of(room).thread_state(room)
    }

    fn unread_in_category(&self, id: &str) -> Vec<String> {
        let inside: HashSet<String> = self
            .state
            .directory_of(id)
            .in_category(id)
            .into_iter()
            .collect();
        self.state
            .rooms
            .iter()
            .filter(|room| {
                inside.contains(&room.id) && icebreak_app_state::state::rooms::unread(room)
            })
            .map(|room| room.id.clone())
            .collect()
    }
}

impl ServerActions for Application {
    fn may_use_external(&self, permission: Permission) -> bool {
        self.may_use_external_in(self.state.selected.as_deref(), permission)
    }

    fn may_use_external_in(&self, room: Option<&str>, permission: Permission) -> bool {
        let Some(room) = room else {
            return true;
        };
        match self.state.directory_of(room).roles_known(room) {
            Some(true) => self.may(room, permission),
            _ => true,
        }
    }

    fn change_notifications(&self, place: String, change: NotificationChange) -> Vec<Effect> {
        if self.state.is_folder(&place) {
            let servers: Vec<String> = self
                .state
                .folder_servers(&place)
                .filter(|server| server.discord)
                .map(|server| server.id.clone())
                .collect();
            if !self.state.discord().online || servers.is_empty() {
                return vec![];
            }
            return vec![Effect::Backend(Command::Server(
                ServerCommand::FolderNotifications { servers, change },
            ))];
        }
        let server_only = matches!(
            change,
            NotificationChange::HideMuted(_)
                | NotificationChange::SuppressEveryone(_)
                | NotificationChange::SuppressRoles(_)
        );
        if let Some((joined, _)) = self.thread_state(&place) {
            return if !server_only && self.state.discord().online && joined {
                vec![Effect::Backend(Command::Room(
                    RoomCommand::ThreadNotifications {
                        room: place,
                        change,
                    },
                ))]
            } else {
                vec![]
            };
        }
        let known = ids::split_room(&place)
            .filter(|(guild, _)| *guild != ids::DM)
            .map(|_| false)
            .or_else(|| ids::split_server(&place).map(|_| true));
        match known {
            Some(server) if self.state.discord().online && (server || !server_only) => {
                vec![Effect::Backend(Command::Room(RoomCommand::Notifications {
                    place,
                    change,
                }))]
            }
            _ => vec![],
        }
    }

    fn preview_server(&self, server: String) -> Vec<Effect> {
        if self.state.preview
            || !self.state.discord().online
            || self.state.server_previews.contains_key(&server)
            || !Network::of(&server)
                .info()
                .servers
                .contains(ServerCapability::Discovery)
        {
            return vec![];
        }
        vec![Effect::Backend(Command::Server(
            ServerCommand::ServerPreview { server },
        ))]
    }

    fn show_server_preview(&mut self, server: String, result: Result<ServerPreview, String>) {
        match result {
            Ok(preview) => {
                self.state.server_previews.insert(server, preview);
            }
            Err(error) => {
                tracing::warn!(%error, "could not show what a server's card shows");
            }
        }
    }

    fn open_server_tag(&mut self, server: String) -> Vec<Effect> {
        if self.state.preview
            || !Network::of(&server)
                .info()
                .servers
                .contains(ServerCapability::ServerTag)
        {
            return vec![];
        }
        if !self.state.discord().online {
            let failed = Err("Discord is out of reach".to_owned());
            self.state.tag_server = Some((server, failed));
            return vec![];
        }
        if self
            .state
            .tag_server
            .as_ref()
            .is_some_and(|(asked, answer)| *asked == server && answer.is_err())
        {
            self.state.tag_server = None;
        }
        vec![Effect::Backend(Command::Server(ServerCommand::TagServer {
            server,
        }))]
    }

    fn show_tag_server(&mut self, server: String, result: TagServerAnswer) {
        if let Err(error) = &result {
            tracing::debug!(%error, "Discord didn't show a server tag's server");
            if self
                .state
                .tag_server
                .as_ref()
                .is_some_and(|(shown, answer)| *shown == server && answer.is_ok())
            {
                return;
            }
        }
        self.state.tag_server = Some((server, result));
    }
}
