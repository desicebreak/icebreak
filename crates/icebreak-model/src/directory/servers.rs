//! What a server's roles and settings let this account do, how it notifies
//! this account, and how its categories are laid out.

use std::sync::Arc;

use crate::chat::{
    ListedCategory, Notifications, Permission, RoleRules, RoleTable, ServerInfo,
    ServerNotifications, ServerRole,
};

/// What an account knows of the servers it's in. `place` is a server id,
/// or the room id of a channel or category in it.
pub trait Servers {
    /// Whether a place is in a server this account knows, once it knows
    /// who it is.
    fn knows(&self, place: &str) -> bool {
        let _ = place;
        false
    }

    /// What the server a place is in says of itself.
    fn server_info(&self, place: &str) -> Option<ServerInfo> {
        let _ = place;
        None
    }

    /// This account's roles in the server a place is in.
    fn my_roles(&self, place: &str) -> Option<Arc<[String]>> {
        let _ = place;
        None
    }

    /// What this account's roles let it do on the Roles page of the server
    /// a place is in.
    fn role_rules(&self, place: &str) -> Option<RoleRules> {
        let _ = place;
        None
    }

    /// The roles of the server a place is in, as a plugin's badges read them.
    fn role_table(&self, place: &str) -> Option<RoleTable> {
        let _ = place;
        None
    }

    /// Whether `user`, holding `roles`, may do what `permission` names in
    /// a server, by its server id, or in a channel of it, by its room id.
    fn member_may(
        &self,
        place: &str,
        user: &str,
        roles: &[String],
        permission: Permission,
    ) -> bool {
        let _ = (place, user, roles, permission);
        false
    }

    /// A server's roles, highest first, without @everyone; empty for a
    /// place that isn't in one, or a server whose roles aren't known.
    fn server_roles(&self, place: &str) -> Vec<ServerRole> {
        let _ = place;
        vec![]
    }

    /// Whether the server a room is in has said what its roles are; none
    /// for a room that isn't a known server's channel.
    fn roles_known(&self, room: &str) -> Option<bool> {
        let _ = room;
        None
    }

    /// Whether this account outranks `user`, holding `roles`, in the
    /// server a place is in, as kicking, banning, timing out, renaming or
    /// changing the roles of someone requires.
    fn outranks(&self, place: &str, user: &str, roles: &[String]) -> bool {
        let _ = (place, user, roles);
        false
    }

    /// Whether this account may give `role` to someone, or take it, in the
    /// server a place is in.
    fn may_grant(&self, place: &str, role: &str) -> bool {
        let _ = (place, role);
        false
    }

    /// How a server, by its server id, or a channel, category or thread in
    /// it, by its room id, notifies this account.
    fn notifications(&self, place: &str) -> Option<Notifications> {
        let _ = place;
        None
    }

    /// How a server notifies this account, with its switches.
    fn server_notifications(&self, server: &str) -> Option<ServerNotifications> {
        let _ = server;
        None
    }

    /// The room id of the category a channel, by its room id, is listed
    /// under.
    fn category_of(&self, room: &str) -> Option<String> {
        let _ = room;
        None
    }

    /// A server's categories this account may see, in the server's order.
    fn categories(&self, server: &str) -> Vec<ListedCategory> {
        let _ = server;
        vec![]
    }

    /// The name of a channel, voice channel, thread or category, by the
    /// server's own id for it, as a server's log names it; whether it holds
    /// messages, which the log marks with `#`.
    fn channel_name(&self, server: &str, id: &str) -> Option<(String, bool)> {
        let _ = (server, id);
        None
    }

    /// A server's own name for one of its roles, by the role's id.
    fn role_name(&self, server: &str, role: &str) -> Option<String> {
        let _ = (server, role);
        None
    }

    /// The server's own name for one of its emoji, by the emoji's id.
    fn emoji_name(&self, server: &str, emoji: &str) -> Option<String> {
        let _ = (server, emoji);
        None
    }

    /// A server's text channels, or its voice channels, that its settings
    /// offer to pick from, in its order: each one's own id and name.
    fn settings_channels(&self, server: &str, voice: bool) -> Vec<(String, String)> {
        let _ = (server, voice);
        vec![]
    }

    /// The voice channels of the server a place is in, in its order: each
    /// one's room id and name.
    fn voice_channels(&self, place: &str) -> Vec<(String, String)> {
        let _ = place;
        vec![]
    }

    /// The room ids of the channels listed under a category, by its room
    /// id.
    fn in_category(&self, category: &str) -> Vec<String> {
        let _ = category;
        vec![]
    }
}
