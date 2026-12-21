//! Discord's ids in Icebreak, as its backend writes them: the network's
//! prefix ([`icebreak_model::network::DISCORD`]) before a guild, a channel
//! or a user. `icebreak-model`'s `ids` reads them as it reads every
//! prefixed network's.

use icebreak_model::ids::DM;

/// The start of every Discord server, channel and sender id.
pub const PREFIX: &str = "discord:";

/// The server part of a DM's room id.
pub const DM_GUILD: &str = DM;

/// The start of a Discord folder's [`ServerFolder::id`](icebreak_model::chat::ServerFolder::id).
pub const FOLDER_PREFIX: &str = "discord-folder:";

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

#[cfg(test)]
mod tests {
    use super::*;
    use icebreak_model::{ids, network::DISCORD};

    #[test]
    fn discords_ids_are_its_networks() {
        assert_eq!(DISCORD.prefix, Some(PREFIX));
        assert_eq!(DISCORD.folder_prefix, Some(FOLDER_PREFIX));
        let room = room_id("10", "11");
        assert_eq!(ids::split_room(&room), parse_room(&room));
        assert_eq!(
            ids::split_server(&server_id("10")),
            parse_server(&server_id("10"))
        );
        assert_eq!(
            sender_user(&sender_id("5")),
            ids::sender_of(&sender_id("5"))
        );
        assert_eq!(
            parse_folder("discord-folder:7"),
            ids::split_folder("discord-folder:7")
        );
        assert_eq!(room_id(DM_GUILD, "20"), "discord:@me:20");
    }
}
