//! Who people are: their names, roles and timeouts in a server, whether
//! they're bots, and a group's owner.

use std::sync::Arc;

use crate::chat::ServerPrivacy;

/// What an account knows of the people it can see.
pub trait People {
    /// This account's own user id, once it's known.
    fn own_id(&self) -> Option<&str> {
        None
    }

    /// A member's name in a server: their nickname there, else their own.
    fn member_name(&self, server: &str, user: &str) -> Option<String> {
        let _ = (server, user);
        None
    }

    /// A member's nickname in a server, when they gave one.
    fn nickname(&self, server: &str, user: &str) -> Option<String> {
        let _ = (server, user);
        None
    }

    /// A member's roles in a server, as last seen.
    fn member_roles(&self, server: &str, user: &str) -> Option<Arc<[String]>> {
        let _ = (server, user);
        None
    }

    /// Until when a member is timed out in a server, in Unix milliseconds.
    fn timed_out_until(&self, server: &str, user: &str) -> Option<u64> {
        let _ = (server, user);
        None
    }

    /// Whether someone is a bot or an app, as far as it's known.
    fn is_bot(&self, user: &str) -> bool {
        let _ = user;
        false
    }

    /// What this account lets a server's members do, as its settings say.
    fn server_privacy(&self, server: &str) -> Option<ServerPrivacy> {
        let _ = server;
        None
    }

    /// Who made a group conversation, who its member list crowns.
    fn group_owner(&self, room: &str) -> Option<String> {
        let _ = room;
        None
    }

    /// Whether this account joined a thread, and whether it's archived.
    fn thread_state(&self, room: &str) -> Option<(bool, bool)> {
        let _ = room;
        None
    }
}
