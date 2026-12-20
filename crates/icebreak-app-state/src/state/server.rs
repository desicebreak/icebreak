//! What this account may do in a room, a server or a category, as the
//! network that lists it worked it out (the conversation area's
//! `ServerQueries` asks it; how a server notifies is there too).

use super::*;
use icebreak_model::chat::{Permission, Permissions};

impl AppState {
    /// Whether this account may do what `permission` names at a place: a
    /// room by its room id, a server by its server id, or a category by its
    /// room id. It is the bit of the set the room's or server's network
    /// worked out ([`ChatRoom::allowed`], [`ChatServer::allowed`],
    /// [`ChatServer::category_allowed`]) where the network does what the
    /// permission needs there ([`Permission::needs`]). No at a place not
    /// listed, such as a channel hidden from this account, a DM and a
    /// Matrix space.
    pub fn may(&self, place: &str, permission: Permission) -> bool {
        if let Some(room) = self.rooms.iter().find(|room| room.id == place) {
            return room.allowed.contains(permission)
                && permission.offered(room.capabilities, room.network.info().servers);
        }
        let Some(server) =
            ids::server_of(place).and_then(|id| self.servers.iter().find(|server| server.id == id))
        else {
            return false;
        };
        let held = if server.id == place {
            server.allowed
        } else {
            category_allowed(server, place)
        };
        held.contains(permission)
            && permission.offered(Network::of(&server.id).info().rooms, server.capabilities)
    }
}

/// What this account may do in a server's category, by its room id;
/// nothing for one not listed.
fn category_allowed(server: &ChatServer, category: &str) -> Permissions {
    server
        .category_allowed
        .binary_search_by(|(id, _)| id.as_ref().cmp(category))
        .map_or_else(|_| Permissions::empty(), |at| server.category_allowed[at].1)
}
