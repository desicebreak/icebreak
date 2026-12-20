//! Icebreak's ids for rooms, servers and senders, and Discord's as it
//! writes them.
//!
//! A network whose [`NetworkInfo`](crate::network::NetworkInfo) has a
//! prefix writes its ids one way: a server is `{prefix}{server}`, a room in
//! it `{prefix}{server}:{room}`, a DM `{prefix}@me:{room}`, and a sender
//! `{prefix}{user}`. The functions before Discord's section read that for
//! any such network, so the app and window ask them rather than naming
//! Discord. They answer none for a Matrix id, which no prefix claims.
//! Every id they hand back is a slice of the id they were given.

use crate::network::NETWORKS;

/// The server part of a DM's room id, on every network with a prefix.
pub const DM: &str = "@me";

/// The id past its network's prefix; none for an id no prefix claims.
fn local(id: &str) -> Option<&str> {
    NETWORKS
        .iter()
        .find_map(|network| id.strip_prefix(network.prefix?))
}

/// A room id's server and room: `{prefix}{server}:{room}`; the server is
/// [`DM`] for a DM.
pub fn split_room(id: &str) -> Option<(&str, &str)> {
    local(id)?.split_once(':')
}

/// A server id's server: `{prefix}{server}`.
pub fn split_server(id: &str) -> Option<&str> {
    local(id).filter(|server| !server.contains(':'))
}

/// The server, and the room for a room id, that a server id or a room id
/// names.
pub fn split_place(id: &str) -> Option<(&str, Option<&str>)> {
    let local = local(id)?;
    Some(match local.split_once(':') {
        Some((server, room)) => (server, Some(room)),
        None => (local, None),
    })
}

/// Whether a room id is a DM's or a group DM's.
pub fn is_dm(id: &str) -> bool {
    split_room(id).is_some_and(|(server, _)| server == DM)
}

/// Whether a room id is a server's room, not a DM's.
pub fn in_server(id: &str) -> bool {
    split_room(id).is_some_and(|(server, _)| server != DM)
}

/// The server id of the server a room id is in: `{prefix}{server}`, the
/// start of the room's id. None for a DM and an id that names no server;
/// a server id names itself.
pub fn server_of(id: &str) -> Option<&str> {
    let local = local(id)?;
    let server = local.split_once(':').map_or(local, |(server, _)| server);
    (server != DM).then(|| &id[..id.len() - local.len() + server.len()])
}

/// The id of `room` in the server, or among the DMs, that `id` (a server
/// id or a room id) is of: the same prefix and server.
pub fn room_beside(id: &str, room: &str) -> Option<String> {
    let local = local(id)?;
    let server = local.split_once(':').map_or(local, |(server, _)| server);
    Some(format!(
        "{}:{room}",
        &id[..id.len() - local.len() + server.len()]
    ))
}

/// The user a sender id names: `{prefix}{user}`; none for Matrix's, whose
/// sender is the user id itself.
pub fn sender_of(sender: &str) -> Option<&str> {
    local(sender)
}

/// Where a message's item falls in its room, for a network whose item ids
/// carry it: Discord's `d:{snowflake}`. None for Matrix's `e:` and `t:`.
pub fn item_order(item: &str) -> Option<u64> {
    item.strip_prefix("d:")?.parse().ok()
}

// Discord's ids, as its backend writes them.

/// The start of every Discord server, channel and sender id.
pub const PREFIX: &str = "discord:";

/// The server part of a DM's room id.
pub const DM_GUILD: &str = DM;

/// The start of a Discord folder's [`crate::chat::ServerFolder::id`].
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

    #[test]
    fn prefixed_ids_read_alike() {
        let room = room_id("10", "11");
        let dm = room_id(DM, "20");
        let server = server_id("10");
        assert_eq!(split_room(&room), Some(("10", "11")));
        assert_eq!(split_room(&server), None);
        assert_eq!(split_server(&server), Some("10"));
        assert_eq!(split_server(&room), None);
        assert_eq!(split_place(&room), Some(("10", Some("11"))));
        assert_eq!(split_place(&server), Some(("10", None)));
        assert_eq!(server_of(&room), Some(server.as_str()));
        assert_eq!(server_of(&server), Some(server.as_str()));
        assert_eq!(server_of(&dm), None);
        assert!(is_dm(&dm) && !is_dm(&room) && !is_dm(&server));
        assert!(in_server(&room) && !in_server(&dm) && !in_server(&server));
        assert_eq!(room_beside(&room, "12"), Some(room_id("10", "12")));
        assert_eq!(room_beside(&server, "12"), Some(room_id("10", "12")));
        assert_eq!(room_beside(&dm, "21"), Some(room_id(DM, "21")));
        assert_eq!(sender_of(&sender_id("5")), Some("5"));
    }

    #[test]
    fn matrix_ids_name_no_server() {
        for id in ["!room:example.org", "@ann:example.org", ""] {
            assert_eq!(split_room(id), None);
            assert_eq!(split_server(id), None);
            assert_eq!(split_place(id), None);
            assert_eq!(server_of(id), None);
            assert_eq!(room_beside(id, "1"), None);
            assert_eq!(sender_of(id), None);
            assert!(!is_dm(id) && !in_server(id));
        }
        assert_eq!(item_order("e:$event"), None);
        assert_eq!(item_order("d:42"), Some(42));
    }
}
