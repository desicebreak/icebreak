//! What one of Discord's own links opens here: the window asks before it
//! maps a link to an action, and the browser opens the rest.

use icebreak_app_state::AppState;
use icebreak_model::ids;
use icebreak_protocol::backend::LinkTarget;

/// Reading a network's link against the state.
pub trait OpenLinks {
    /// Whether Icebreak can show the place one of a network's links names,
    /// as the action it maps to would; the browser opens the rest, such as
    /// a server the account isn't in, or any link while Discord is offline.
    fn opens_link(&self, target: &LinkTarget) -> bool;
}

impl OpenLinks for AppState {
    fn opens_link(&self, target: &LinkTarget) -> bool {
        let server = |id: &str| self.servers.iter().any(|server| server.id == id);
        match target {
            LinkTarget::Invite(_) | LinkTarget::OAuth(_) | LinkTarget::Gift(_) => {
                self.discord().online || self.preview
            }
            // The event is looked up before it shows.
            LinkTarget::Event { server: id, .. } => {
                (self.discord().online || self.preview) && server(id)
            }
            LinkTarget::DirectMessages => self.discord().linked,
            LinkTarget::Server(id) => server(id),
            LinkTarget::Room { id, .. } => {
                self.rooms.iter().any(|known| known.id == *id)
                    // One not listed may be a thread, which opening asks for.
                    || (self.discord().online
                        && !self.preview
                        && ids::split_room(id).is_some_and(|(guild, _)| guild != ids::DM)
                        && ids::server_of(id).is_some_and(server))
            }
            LinkTarget::Profile(user) => {
                self.discord().online
                    || self
                        .discord()
                        .friends
                        .iter()
                        .any(|friend| &friend.id == user)
                    || (self.selected_room().is_some() && self.person(user).is_some())
            }
        }
    }
}
