//! What one of Discord's own links opens here: the window asks before it
//! maps a link to an action, and the browser opens the rest.

use icebreak_app_state::AppState;
use icebreak_discord_text::discord::{self, DiscordRoute};
use icebreak_model::ids;

/// Reading a Discord link against the state.
pub trait DiscordLinks {
    /// Whether Icebreak can show the place one of Discord's links names, as
    /// the action it maps to would; the browser opens the rest, such as a
    /// server the account isn't in, or any link while Discord is offline.
    fn opens_discord_route(&self, route: &DiscordRoute) -> bool;
}

impl DiscordLinks for AppState {
    fn opens_discord_route(&self, route: &DiscordRoute) -> bool {
        let server = |guild: &str| {
            let id = discord::server_id(guild);
            self.servers.iter().any(|server| server.id == id)
        };
        match route {
            DiscordRoute::Invite { .. } => self.discord().online || self.preview,
            DiscordRoute::Authorize { .. } => self.discord().online || self.preview,
            // The event is looked up before it shows.
            DiscordRoute::Event { guild, .. } => {
                (self.discord().online || self.preview) && server(guild)
            }
            DiscordRoute::Gift { .. } => self.discord().online || self.preview,
            // A plugin's sign-in coming back, whatever is open.
            #[cfg(feature = "plugins")]
            DiscordRoute::PluginSignIn { .. } => self.plugins.is_some(),
            #[cfg(not(feature = "plugins"))]
            DiscordRoute::PluginSignIn { .. } => false,
            DiscordRoute::DirectMessages => self.discord().linked,
            DiscordRoute::Server { guild } => server(guild),
            DiscordRoute::Channel { guild, channel }
            | DiscordRoute::Message { guild, channel, .. } => {
                let room = discord::room_id(guild, channel);
                self.rooms.iter().any(|known| known.id == room)
                    // One not listed may be a thread, which opening asks for.
                    || (self.discord().online
                        && !self.preview
                        && guild != ids::DM
                        && server(guild))
            }
            DiscordRoute::User { user } => {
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
