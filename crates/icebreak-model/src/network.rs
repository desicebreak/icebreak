//! Which network a room is on, and what that network lets Icebreak do there.
//! A room's id names its network: an id that starts with a network's prefix
//! is that network's ([`crate::ids`]), and every other id is a Matrix
//! room's. Code that has only an id reads it with [`Network::of`]; a
//! [`crate::chat::ChatRoom`] carries its network and the capabilities the
//! backend gave it.
//!
//! Each network's static facts are a [`NetworkInfo`]: its stable id, the
//! name and icon shown, the prefix of its ids, its markup, and the most its
//! accounts, rooms, servers and calls can do ([`crate::capability`]). An
//! account signed in is an [`AccountKey`].

use enumset::enum_set;

use crate::capability::{
    AccountCapabilities, AccountCapability, CallCapabilities, CallCapability, Capability,
    RoomCapabilities, ServerCapabilities,
};

/// The network a room, a server or a call is on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Network {
    #[default]
    Matrix,
    Discord,
    Fluxer,
}

impl Network {
    /// The network a room or server id names: the one whose prefix it
    /// starts with, else Matrix, which owns the ids no prefix claims.
    pub fn of(id: &str) -> Self {
        if DISCORD.prefix.is_some_and(|prefix| id.starts_with(prefix)) {
            Self::Discord
        } else if FLUXER.prefix.is_some_and(|prefix| id.starts_with(prefix)) {
            Self::Fluxer
        } else {
            Self::Matrix
        }
    }

    /// The network these facts are of.
    pub fn of_info(info: &NetworkInfo) -> Self {
        if *info == FLUXER {
            Self::Fluxer
        } else if *info == DISCORD {
            Self::Discord
        } else {
            Self::Matrix
        }
    }

    /// Its static facts.
    pub fn info(self) -> &'static NetworkInfo {
        match self {
            Self::Matrix => &MATRIX,
            Self::Discord => &DISCORD,
            Self::Fluxer => &FLUXER,
        }
    }

    /// The most Icebreak can do in this network's rooms, which a room the
    /// backend builds starts from.
    pub fn capabilities(self) -> RoomCapabilities {
        self.info().rooms
    }
}

/// How a network's messages mark up their text, which picks the
/// `icebreak-text` dialect that reads and writes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Markup {
    /// Discord's flavour of Markdown: `**bold**`, `||spoilers||`, `<@id>`
    /// mentions and `<:name:id>` emoji.
    ChatMarkdown,
    /// CommonMark, sent with Matrix's HTML body beside it.
    MatrixHtml,
}

/// A network's static facts, the same for every account of it. Two are the
/// same network when their ids are.
#[derive(Debug)]
pub struct NetworkInfo {
    /// Stable, and kept in files: `discord`, `matrix`, `fluxer`.
    pub id: &'static str,
    /// Its name as shown.
    pub name: &'static str,
    /// The theme's icon for it.
    pub icon: &'static str,
    /// The start of every room, server and sender id of it; none for the
    /// network that owns the ids no prefix claims, Matrix.
    pub prefix: Option<&'static str>,
    /// The start of the id of a folder of its servers, as the rail lists
    /// it; none for a network without folders.
    pub folder_prefix: Option<&'static str>,
    pub markup: Markup,
    /// The most any of its accounts, rooms, servers and calls can do; each
    /// one may do less.
    pub accounts: AccountCapabilities,
    pub rooms: RoomCapabilities,
    pub servers: ServerCapabilities,
    pub calls: CallCapabilities,
}

impl PartialEq for NetworkInfo {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for NetworkInfo {}

/// Every network Icebreak knows, for code that asks each in turn, such as
/// [`crate::ids`] reading an id's prefix.
pub static NETWORKS: [&NetworkInfo; 3] = [&DISCORD, &MATRIX, &FLUXER];

pub static FLUXER: NetworkInfo = NetworkInfo {
    id: "fluxer",
    name: "Fluxer",
    icon: "fluxer",
    prefix: Some("f:"),
    folder_prefix: None,
    markup: Markup::ChatMarkdown,
    accounts: enum_set!(AccountCapability::DirectMessages | AccountCapability::Mfa),
    rooms: enum_set!(
        Capability::Reactions
            | Capability::Edit
            | Capability::DeleteForEveryone
            | Capability::Typing
            | Capability::Search
    ),
    servers: ServerCapabilities::empty(),
    calls: CallCapabilities::empty(),
};

pub static DISCORD: NetworkInfo = NetworkInfo {
    id: "discord",
    name: "Discord",
    icon: "discord",
    prefix: Some("discord:"),
    folder_prefix: Some("discord-folder:"),
    markup: Markup::ChatMarkdown,
    accounts: enum_set!(
        AccountCapability::Friends
            | AccountCapability::Notes
            | AccountCapability::DirectMessages
            | AccountCapability::GroupDms
            | AccountCapability::DmCalls
            | AccountCapability::CustomStatus
            | AccountCapability::Activities
            | AccountCapability::Gifts
            | AccountCapability::LinkedAccounts
            | AccountCapability::Mfa
            | AccountCapability::SavedAccounts
            | AccountCapability::Profiles
            | AccountCapability::PlacesUsed
    ),
    // Everything but end-to-end encrypted messages and read receipts.
    rooms: enum_set!(
        Capability::Forward
            | Capability::Spoilers
            | Capability::Categories
            | Capability::DmCalls
            | Capability::Pins
            | Capability::SavedMessages
            | Capability::Search
            | Capability::GroupDms
            | Capability::Threads
            | Capability::Forum
            | Capability::Polls
            | Capability::Stickers
            | Capability::VoiceMessages
            | Capability::Reactions
            | Capability::Slowmode
            | Capability::SuppressEmbeds
            | Capability::Edit
            | Capability::DeleteForEveryone
            | Capability::Typing
            | Capability::Silent
            | Capability::MarkUnread
            | Capability::Commands
            | Capability::Gifs
            | Capability::Beside
            | Capability::Favorites
            | Capability::Notifications
            | Capability::RemoveReactions
            | Capability::Report
    ),
    servers: ServerCapabilities::all(),
    // Its calls are end-to-end encrypted by DAVE.
    calls: CallCapabilities::all(),
};

pub static MATRIX: NetworkInfo = NetworkInfo {
    id: "matrix",
    name: "Matrix",
    icon: "matrix",
    prefix: None,
    folder_prefix: None,
    markup: Markup::MatrixHtml,
    accounts: enum_set!(AccountCapability::DirectMessages | AccountCapability::Verification),
    rooms: enum_set!(
        Capability::Forward
            | Capability::Reactions
            | Capability::Edit
            | Capability::DeleteForEveryone
            | Capability::Encryption
            | Capability::ReadReceipts
            | Capability::Typing
    ),
    // A space lists rooms, and no more yet.
    servers: ServerCapabilities::empty(),
    // Screen sharing waits on its MatrixRTC side.
    calls: enum_set!(CallCapability::Video | CallCapability::Encrypted),
};

/// An account signed in on this device, whichever its network: an index
/// into the table of the accounts running.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AccountKey(u16);

impl AccountKey {
    pub const fn new(index: u16) -> Self {
        Self(index)
    }

    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_ids_name_their_network() {
        assert_eq!(Network::of("!room:example.org"), Network::Matrix);
        assert_eq!(Network::of("@ann:example.org"), Network::Matrix);
        assert_eq!(
            Network::of(&crate::ids::room_in(Network::Discord, "10", "11")),
            Network::Discord
        );
        assert_eq!(
            Network::of(&crate::ids::room_in(Network::Discord, crate::ids::DM, "20")),
            Network::Discord
        );
        assert_eq!(
            Network::of(&crate::ids::server_in(Network::Discord, "10")),
            Network::Discord
        );
        assert_eq!(Network::of(""), Network::Matrix);
    }

    #[test]
    fn fluxer_channels_keep_their_account_and_guild() {
        let room = "f:account.12:34";
        assert_eq!(Network::of(room), Network::Fluxer);
        assert_eq!(Network::of_info(&FLUXER), Network::Fluxer);
        assert_eq!(crate::ids::server_of(room), Some("f:account.12"));
        assert!(crate::ids::is_dm("f:@me:account.34"));
        assert_eq!(crate::ids::server_of("f:@me:account.34"), None);
    }

    #[test]
    fn each_network_has_its_own_facts() {
        assert_eq!(Network::Discord.info().id, "discord");
        assert_eq!(Network::Matrix.info().id, "matrix");
        assert_ne!(Network::Discord.info(), Network::Matrix.info());
        assert_eq!(
            Network::of(&crate::ids::server_in(Network::Discord, "10"))
                .info()
                .prefix,
            Some("discord:")
        );
        assert_eq!(Network::of("!room:example.org").info().prefix, None);
    }

    #[test]
    fn the_sets_are_small() {
        assert_eq!(size_of::<RoomCapabilities>(), 4);
        assert_eq!(size_of::<ServerCapabilities>(), 2);
        assert_eq!(size_of::<AccountCapabilities>(), 2);
        assert_eq!(size_of::<CallCapabilities>(), 1);
        assert_eq!(size_of::<crate::chat::Permissions>(), 8);
    }
}
