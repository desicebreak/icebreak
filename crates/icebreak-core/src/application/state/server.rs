//! What this account may do in a Discord server, and how the server notifies
//! (the behaviour is in the conversation area; this file holds the types)

use super::*;
#[cfg(feature = "discord")]
use crate::chat::NotifyLevel;
use crate::chat::{
    DiscordCommand, NotificationChange, Notifications, Permission, ServerNotifications,
    ServerPreview, ServerRole, TagServerAnswer,
};
#[cfg(feature = "discord")]
use icebreak_discord::{marked::MarkedServer, notifications::Level, ready::permission};

/// The Discord server and, for a room id, the channel or category a place
/// names: a server id or a room id.
#[cfg(feature = "discord")]
pub fn place(place: &str) -> Option<(&str, Option<&str>)> {
    match discord::parse_room(place) {
        Some((guild, channel)) => Some((guild, Some(channel))),
        None => discord::parse_server(place).map(|guild| (guild, None)),
    }
}
