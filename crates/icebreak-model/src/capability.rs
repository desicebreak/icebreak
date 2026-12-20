//! What a network lets Icebreak do, as sets the UI asks rather than asking
//! which network something is on: in a room ([`Capability`]), a server
//! ([`ServerCapability`]), an account ([`AccountCapability`]) and a call
//! ([`CallCapability`]). Each set is an [`EnumSet`]: one machine word,
//! `Copy`, a bit test to ask. A network's
//! [`NetworkInfo`](crate::network::NetworkInfo) holds the most any of its
//! rooms, servers, accounts and calls can do.

use enumset::{EnumSet, EnumSetType};

/// What Icebreak can do in a room of a network. It takes in the eight
/// questions of [`Capabilities`](crate::network::Capabilities), which rooms
/// answer today, with the server's and account's among them, so a room
/// answers them alone.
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
