//! What a network lets Icebreak do, as sets the UI asks rather than asking
//! which network something is on: in a room ([`Capability`]), a server
//! ([`ServerCapability`]), an account ([`AccountCapability`]) and a call
//! ([`CallCapability`]). Each set is an [`EnumSet`]: one machine word,
//! `Copy`, a bit test to ask. A network's
//! [`NetworkInfo`](crate::network::NetworkInfo) holds the most any of its
//! rooms, servers, accounts and calls can do.

use enumset::{EnumSet, EnumSetType};

use crate::chat::Permission;

/// What Icebreak can do in a room of a network. A room answers for its
/// server and account too (categories, DM calls, group DMs), so the UI asks
/// the room alone.
#[derive(Debug, Hash, EnumSetType)]
pub enum Capability {
    /// Messages can be forwarded into it, and from it, within its network.
    Forward,
    /// Its messages hide text between `||` until clicked.
    Spoilers,
    /// Its server lists channels under categories of its own.
    Categories,
    /// A DM or group DM has a call of its own.
    DmCalls,
    /// It lists its pinned messages.
    Pins,
    /// Its messages can be bookmarked and reminded of, for For Later.
    SavedMessages,
    /// Its messages can be searched.
    Search,
    /// Friends can be added to a DM, which makes a group of it.
    GroupDms,
    /// A text channel lists its threads, and threads start in it.
    Threads,
    /// A forum, whose posts show in place of messages.
    Forum,
    Polls,
    Stickers,
    VoiceMessages,
    /// Who reacted with an emoji can be listed.
    Reactions,
    /// A wait between each member's messages.
    Slowmode,
    /// Links' previews can be taken off a message.
    SuppressEmbeds,
    Edit,
    /// A message can be deleted for everyone.
    DeleteForEveryone,
    /// Its messages can be end-to-end encrypted.
    Encryption,
    /// Others see how far this account read.
    ReadReceipts,
    Typing,
    /// A message can be sent without notifying anyone: `@silent` at its start.
    Silent,
    /// A message can be marked unread, so reading starts there again.
    MarkUnread,
    /// Its apps' slash commands can be run from the composer.
    Commands,
    /// The composer's GIF picker searches its network's GIFs.
    Gifs,
    /// Its messages can show beside the open room's.
    Beside,
    /// It can go in the account's Favorites, which its network keeps.
    Favorites,
    /// How it notifies this account can be changed, and its network keeps
    /// it.
    Notifications,
    /// Another's reaction can be taken off a message, by those who manage
    /// its messages.
    RemoveReactions,
    /// Another's message can be reported to the network, by walking its
    /// report menu.
    Report,
}

/// What Icebreak can do in a server of a network.
#[derive(Debug, Hash, EnumSetType)]
pub enum ServerCapability {
    Categories,
    Roles,
    /// Channels and categories change what roles and members may do there.
    Overwrites,
    Bans,
    AuditLog,
    Invites,
    Onboarding,
    Boosts,
    /// A tag its members can wear by their names.
    ServerTag,
    Discovery,
    /// Its own emoji, stickers and sounds, which its settings manage.
    Expressions,
    ScheduledEvents,
    Templates,
    Webhooks,
}

/// What an account of a network can do.
#[derive(Debug, Hash, EnumSetType)]
pub enum AccountCapability {
    Friends,
    /// A note about another person, which only this account sees.
    Notes,
    DirectMessages,
    GroupDms,
    DmCalls,
    CustomStatus,
    /// It shows what it's doing, such as a game, and sees what others are.
    Activities,
    Gifts,
    /// Accounts elsewhere its profile shows.
    LinkedAccounts,
    /// Signing in takes a second factor.
    Mfa,
    /// More than one account is saved on this device, one of them active.
    SavedAccounts,
    /// Devices verify each other, and keys come back from a recovery key.
    Verification,
    /// A person's profile is fetched from the network, with their username,
    /// roles and bio, rather than made from what a room knows.
    Profiles,
    /// Its settings count how much each place is used, which ranks places
    /// to go and to forward to.
    PlacesUsed,
}

/// What a call on a network can do.
#[derive(Debug, Hash, EnumSetType)]
pub enum CallCapability {
    ScreenShare,
    /// Watching another's shared screen.
    Watch,
    Soundboard,
    /// Choosing the region the call runs in.
    Regions,
    Video,
    /// End-to-end encrypted.
    Encrypted,
}

pub type RoomCapabilities = EnumSet<Capability>;
pub type ServerCapabilities = EnumSet<ServerCapability>;
pub type AccountCapabilities = EnumSet<AccountCapability>;
pub type CallCapabilities = EnumSet<CallCapability>;

/// What a network must do for Icebreak to act on a permission there.
/// Matrix's power levels let a moderator kick, say, but Icebreak kicks only
/// in servers with roles, so the answer there stays no.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Needs {
    Nothing,
    Room(Capability),
    Server(ServerCapability),
}

impl Permission {
    /// What a network must do for this permission to mean anything there.
    pub const fn needs(self) -> Needs {
        use Permission as P;
        match self {
            P::ViewChannel
            | P::SendMessages
            | P::ReadHistory
            | P::AttachFiles
            | P::EmbedLinks
            | P::ManageMessages
            | P::Connect
            | P::UseExternalEmojis => Needs::Nothing,
            P::SendPolls => Needs::Room(Capability::Polls),
            P::SendVoiceMessages => Needs::Room(Capability::VoiceMessages),
            P::CreatePublicThreads | P::CreatePrivateThreads | P::ManageThreads => {
                Needs::Room(Capability::Threads)
            }
            P::UseExternalStickers => Needs::Room(Capability::Stickers),
            P::CreateInvite => Needs::Server(ServerCapability::Invites),
            P::Ban => Needs::Server(ServerCapability::Bans),
            P::Kick
            | P::Moderate
            | P::ManageRoles
            | P::ChangeNickname
            | P::ManageNicknames
            | P::MuteMembers
            | P::DeafenMembers
            | P::MoveMembers
            | P::Settings
            | P::ManageServer
            | P::Administrator => Needs::Server(ServerCapability::Roles),
            P::ManageChannels => Needs::Server(ServerCapability::Categories),
            P::ViewAuditLog => Needs::Server(ServerCapability::AuditLog),
            P::ManageExpressions | P::CreateExpressions => {
                Needs::Server(ServerCapability::Expressions)
            }
            P::CreateEvents => Needs::Server(ServerCapability::ScheduledEvents),
            P::ManageWebhooks => Needs::Server(ServerCapability::Webhooks),
        }
    }

    /// Whether a place whose room and server can do `rooms` and `servers`
    /// gives this permission a use.
    pub fn offered(self, rooms: RoomCapabilities, servers: ServerCapabilities) -> bool {
        match self.needs() {
            Needs::Nothing => true,
            Needs::Room(capability) => rooms.contains(capability),
            Needs::Server(capability) => servers.contains(capability),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{chat::Permissions, network::Network};

    #[test]
    fn discord_offers_every_permission() {
        let discord = Network::Discord.info();
        for permission in Permissions::all() {
            assert!(
                permission.offered(discord.rooms, discord.servers),
                "{permission:?}"
            );
        }
    }

    #[test]
    fn matrix_offers_what_its_rooms_do() {
        let matrix = Network::Matrix.info();
        let offered: Permissions = Permissions::all()
            .iter()
            .filter(|permission| permission.offered(matrix.rooms, matrix.servers))
            .collect();
        use Permission as P;
        assert_eq!(
            offered,
            P::ViewChannel
                | P::SendMessages
                | P::ReadHistory
                | P::AttachFiles
                | P::EmbedLinks
                | P::ManageMessages
                | P::Connect
                | P::UseExternalEmojis
        );
    }
}
