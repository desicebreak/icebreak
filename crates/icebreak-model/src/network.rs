//! Which network a room is on, and what that network lets Icebreak do there.
//! A room's id names its network: Discord's ids are built in
//! `icebreak-core`'s `discord`, and every other id is a Matrix room's. Code that has
//! only an id reads it with [`Network::of`]; a [`crate::chat::ChatRoom`]
//! carries its network and capabilities, which the backend sets.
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
}

impl Network {
    /// The network a room or server id names: the one whose prefix it
    /// starts with, else Matrix, which owns the ids no prefix claims.
    pub fn of(id: &str) -> Self {
        if DISCORD.prefix.is_some_and(|prefix| id.starts_with(prefix)) {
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
        }
    }

    /// What Icebreak can do in this network's rooms.
    pub const fn capabilities(self) -> Capabilities {
        match self {
            Self::Matrix => Capabilities {
                forward: true,
                spoilers: false,
                categories: false,
                dm_calls: false,
                pins: false,
                search: false,
                group_dms: false,
                threads: false,
            },
            Self::Discord => Capabilities {
                forward: true,
                spoilers: true,
                categories: true,
                dm_calls: true,
                pins: true,
                search: true,
                group_dms: true,
                threads: true,
            },
        }
    }
}

/// What a room's network lets Icebreak do there, for the UI to follow rather
/// than asking which network the room is on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Capabilities {
    /// Messages can be forwarded into it, and from it, within its network.
    pub forward: bool,
    /// Its messages hide text between `||` until clicked.
    pub spoilers: bool,
    /// Its server lists channels under categories of its own.
    pub categories: bool,
    /// A DM or group DM has a call of its own.
    pub dm_calls: bool,
    /// A DM, group DM or server text channel lists its pinned messages.
    pub pins: bool,
    /// A DM's, group DM's or server text channel's messages can be searched.
    pub search: bool,
    /// Friends can be added to a DM, which makes a group of it, or to a
    /// group DM.
    pub group_dms: bool,
    /// A server text channel lists its threads, and threads start in it.
    pub threads: bool,
}

impl Capabilities {
    /// The same answers as a [`RoomCapabilities`] set.
    pub fn set(self) -> RoomCapabilities {
        [
            (self.forward, Capability::Forward),
            (self.spoilers, Capability::Spoilers),
            (self.categories, Capability::Categories),
            (self.dm_calls, Capability::DmCalls),
            (self.pins, Capability::Pins),
            (self.search, Capability::Search),
            (self.group_dms, Capability::GroupDms),
            (self.threads, Capability::Threads),
        ]
        .into_iter()
        .filter(|(holds, _)| *holds)
        .map(|(_, capability)| capability)
        .collect()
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
    /// Stable, and kept in files: `discord`, `matrix`.
    pub id: &'static str,
    /// Its name as shown.
    pub name: &'static str,
    /// The theme's icon for it.
    pub icon: &'static str,
    /// The start of every room, server and sender id of it; none for the
    /// network that owns the ids no prefix claims, Matrix.
    pub prefix: Option<&'static str>,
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

pub static DISCORD: NetworkInfo = NetworkInfo {
    id: "discord",
    name: "Discord",
    icon: "discord",
    prefix: Some(crate::ids::PREFIX),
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
    ),
    // Everything but end-to-end encrypted messages and read receipts.
    rooms: enum_set!(
        Capability::Forward
            | Capability::Spoilers
            | Capability::Categories
            | Capability::DmCalls
            | Capability::Pins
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
    calls: enum_set!(
        CallCapability::ScreenShare | CallCapability::Video | CallCapability::Encrypted
    ),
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
            Network::of(&crate::ids::room_id("10", "11")),
            Network::Discord
        );
        assert_eq!(
            Network::of(&crate::ids::room_id(crate::ids::DM_GUILD, "20")),
            Network::Discord
        );
        assert_eq!(Network::of(&crate::ids::server_id("10")), Network::Discord);
        assert_eq!(Network::of(""), Network::Matrix);
    }

    #[test]
    fn each_network_has_its_own_facts() {
        assert_eq!(Network::Discord.info().id, "discord");
        assert_eq!(Network::Matrix.info().id, "matrix");
        assert_ne!(Network::Discord.info(), Network::Matrix.info());
        assert_eq!(
            Network::of(&crate::ids::server_id("10")).info().prefix,
            Some(crate::ids::PREFIX)
        );
        assert_eq!(Network::of("!room:example.org").info().prefix, None);
    }

    #[test]
    fn the_room_capabilities_answer_as_the_old_table_does() {
        let eight = enum_set!(
            Capability::Forward
                | Capability::Spoilers
                | Capability::Categories
                | Capability::DmCalls
                | Capability::Pins
                | Capability::Search
                | Capability::GroupDms
                | Capability::Threads
        );
        for network in [Network::Discord, Network::Matrix] {
            let old = network.capabilities().set();
            assert_eq!(network.info().rooms & eight, old, "{network:?}");
        }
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
