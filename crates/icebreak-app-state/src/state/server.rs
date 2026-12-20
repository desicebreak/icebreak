//! What this account may do in a Discord server, and how the server notifies
//! (the behaviour is in the conversation area; this file holds the types)

#[cfg(feature = "discord")]
use super::*;

/// The Discord server and, for a room id, the channel or category a place
/// names: a server id or a room id.
#[cfg(feature = "discord")]
pub fn place(place: &str) -> Option<(&str, Option<&str>)> {
    match discord::parse_room(place) {
        Some((guild, channel)) => Some((guild, Some(channel))),
        None => discord::parse_server(place).map(|guild| (guild, None)),
    }
}
