//! The rare, account-wide questions the app asks of a network's own records:
//! a member's name, roles and timeout in a server, whether someone is a bot,
//! a server's privacy and a group's owner. Menus and admin dialogs ask as
//! they open; nothing asks per frame.
//!
//! A network answers from what it already holds: Discord's snapshot is its
//! directory, so publishing an account's view shares the snapshot and copies
//! nothing. Each answer defaults to "unknown", which a network without that
//! kind of record keeps.
//!
//! Ids are the app's ([`crate::ids`]): a server's or a room's as its list
//! has it, a person's as their sender id without the prefix.

use std::{any::Any, sync::Arc};

use crate::chat::ServerPrivacy;

/// What an account knows of the people and places it can see, asked when
/// a menu or a dialog needs it.
pub trait Directory: Any + Send + Sync {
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

    /// The records themselves, for the code that still reads a network's
    /// own types until they move into the network's crates.
    fn as_any(&self) -> &dyn Any;
}

/// A directory that knows nothing, for a network that keeps no records of
/// its own, and before an account has said anything.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoDirectory;

impl Directory for NoDirectory {
    fn as_any(&self) -> &dyn Any {
        self
    }
}
