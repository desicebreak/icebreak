//! Discord's ids as Icebreak writes them: a server, a channel, a DM, a
//! sender and a message item. They can't collide with Matrix ids, and
//! nothing here needs the Discord service, so every build has them.

/// The start of every Discord server, channel and sender id.
pub const PREFIX: &str = "discord:";

/// The server part of a DM's room id.
pub const DM_GUILD: &str = "@me";

/// The start of a Discord folder's [`crate::chat::ServerFolder::id`].
pub(crate) const FOLDER_PREFIX: &str = "discord-folder:";

/// The Discord folder a rail tile names.
pub fn parse_folder(id: &str) -> Option<&str> {
    id.strip_prefix(FOLDER_PREFIX)
}

pub fn server_id(guild: &str) -> String {
    format!("{PREFIX}{guild}")
}

pub fn room_id(guild: &str, channel: &str) -> String {
    format!("{PREFIX}{guild}:{channel}")
}

/// The sender of a Discord user's messages in Icebreak's timeline.
pub fn sender_id(user: &str) -> String {
    format!("{PREFIX}{user}")
}

/// The Discord user a timeline message's sender names; none for Matrix.
pub fn sender_user(sender: &str) -> Option<&str> {
    sender.strip_prefix(PREFIX)
}

/// The Discord server and channel of a channel's room id.
pub fn parse_room(id: &str) -> Option<(&str, &str)> {
    id.strip_prefix(PREFIX)?.split_once(':')
}

/// The Discord server a server id names, as [`server_id`] makes it.
pub fn parse_server(id: &str) -> Option<&str> {
    id.strip_prefix(PREFIX).filter(|guild| !guild.contains(':'))
}

/// Where a Discord message's item falls in its channel: its snowflake.
pub fn item_order(item: &str) -> Option<u64> {
    item.strip_prefix("d:")?.parse().ok()
}
