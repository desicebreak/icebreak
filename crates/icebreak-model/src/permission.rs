pub const CREATE_INSTANT_INVITE: u64 = 1 << 0;
pub const KICK_MEMBERS: u64 = 1 << 1;
pub const BAN_MEMBERS: u64 = 1 << 2;
pub const ADMINISTRATOR: u64 = 1 << 3;
pub const MANAGE_CHANNELS: u64 = 1 << 4;
pub const MANAGE_GUILD: u64 = 1 << 5;
/// Adding a reaction nobody has added to a message yet; adding to one
/// already there needs only reading the channel's history.
pub const ADD_REACTIONS: u64 = 1 << 6;
pub const VIEW_AUDIT_LOG: u64 = 1 << 7;
/// Deleting others' messages and removing their reactions.
pub const MANAGE_MESSAGES: u64 = 1 << 13;
pub const VIEW_CHANNEL: u64 = 1 << 10;
pub const SEND_MESSAGES: u64 = 1 << 11;
/// Links sent show their previews.
pub const EMBED_LINKS: u64 = 1 << 14;
pub const ATTACH_FILES: u64 = 1 << 15;
pub const READ_MESSAGE_HISTORY: u64 = 1 << 16;
pub const MENTION_EVERYONE: u64 = 1 << 17;
pub const VIEW_GUILD_ANALYTICS: u64 = 1 << 19;
pub const CONNECT: u64 = 1 << 20;
pub const SPEAK: u64 = 1 << 21;
/// Muting, deafening and moving members in voice channels; moving
/// takes them out of voice too.
pub const MUTE_MEMBERS: u64 = 1 << 22;
pub const DEAFEN_MEMBERS: u64 = 1 << 23;
pub const MOVE_MEMBERS: u64 = 1 << 24;
pub const CHANGE_NICKNAME: u64 = 1 << 26;
pub const MANAGE_NICKNAMES: u64 = 1 << 27;
pub const MANAGE_ROLES: u64 = 1 << 28;
pub const MANAGE_WEBHOOKS: u64 = 1 << 29;
/// Changing and deleting any of a server's emoji, stickers and sounds.
pub const MANAGE_GUILD_EXPRESSIONS: u64 = 1 << 30;
/// Using another server's emoji, for those with Nitro.
pub const USE_EXTERNAL_EMOJIS: u64 = 1 << 18;
/// Editing and cancelling any of a server's scheduled events.
pub const MANAGE_EVENTS: u64 = 1 << 33;
/// Seeing every private thread, and sending in locked ones.
pub const MANAGE_THREADS: u64 = 1 << 34;
pub const CREATE_PUBLIC_THREADS: u64 = 1 << 35;
pub const CREATE_PRIVATE_THREADS: u64 = 1 << 36;
/// Sending another server's stickers, for those with Nitro.
pub const USE_EXTERNAL_STICKERS: u64 = 1 << 37;
pub const SEND_MESSAGES_IN_THREADS: u64 = 1 << 38;
/// Timing members out.
pub const MODERATE_MEMBERS: u64 = 1 << 40;
/// Playing the soundboard's sounds in voice channels, with `SPEAK`.
pub const USE_SOUNDBOARD: u64 = 1 << 42;
/// Adding emoji, stickers and sounds, and changing one's own.
pub const CREATE_GUILD_EXPRESSIONS: u64 = 1 << 43;
/// Creating scheduled events, and editing and cancelling one's own.
pub const CREATE_EVENTS: u64 = 1 << 44;
/// Playing other servers' sounds, for those with Nitro.
pub const USE_EXTERNAL_SOUNDS: u64 = 1 << 45;
/// Sending voice messages, which Discord's client asks in a server's
/// channels and not in DMs.
pub const SEND_VOICE_MESSAGES: u64 = 1 << 46;
/// Posting polls, besides sending messages.
pub const SEND_POLLS: u64 = 1 << 49;
/// Pinning messages and unpinning them, which `MANAGE_MESSAGES` once gave.
pub const PIN_MESSAGES: u64 = 1 << 51;
/// Sending without waiting out a channel's slowmode, which
/// `MANAGE_MESSAGES` and `MANAGE_CHANNELS` give too.
pub const BYPASS_SLOWMODE: u64 = 1 << 52;
/// Every permission, as the owner and administrators hold.
pub const ALL: u64 = u64::MAX;
/// Any of these opens a server's settings, as Discord's client has it
/// in `canAccessGuildSettings`.
pub const SETTINGS: u64 = MANAGE_GUILD
    | MANAGE_ROLES
    | ADMINISTRATOR
    | BAN_MEMBERS
    | MANAGE_NICKNAMES
    | CREATE_GUILD_EXPRESSIONS
    | MANAGE_GUILD_EXPRESSIONS
    | MANAGE_WEBHOOKS
    | VIEW_AUDIT_LOG
    | VIEW_GUILD_ANALYTICS;
