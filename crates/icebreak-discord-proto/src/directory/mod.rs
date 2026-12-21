//! The snapshot is the Discord account's [`Directory`]: an account's view
//! shares the snapshot it was built from, so the app's rare questions about
//! people and places read the service's own records and copy nothing. Each
//! area's answers are in a file of their own, as the model splits them.

mod apps;
mod channels;
mod expressions;
mod people;
mod servers;
mod threads;

use std::any::Any;

use icebreak_model::{directory::Directory, ids};

use crate::{marked::MarkedServer, snapshot::Snapshot};

impl Directory for Snapshot {
    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl Snapshot {
    /// The server a server id or a room id is in, the channel a room id
    /// names, and this account's user id; none until the account is known,
    /// and for a place of no server it's in.
    pub fn place<'a, 'b>(
        &'a self,
        at: &'b str,
    ) -> Option<(&'a MarkedServer, Option<&'b str>, &'a str)> {
        let (guild, channel) = ids::split_place(at)?;
        let server = self.servers.iter().find(|server| server.id == guild)?;
        Some((server, channel, self.user_id.as_deref()?))
    }
}
