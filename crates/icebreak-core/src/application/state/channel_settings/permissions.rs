//! Discord's permissions as a channel's or category's Permissions page
//! (the behaviour is in the admin area; this file holds the types)

use crate::chat::ChannelKind;
use crate::i18n::later;

pub const GENERAL: &[u32] = &[10, 4, 28, 29];
pub const MEMBERSHIP: &[u32] = &[0];
pub const TEXT: &[u32] = &[
    11, 38, 35, 36, 14, 15, 6, 18, 37, 17, 13, 51, 52, 34, 16, 12, 46, 49,
];
pub const VOICE: &[u32] = &[20, 21, 9, 42, 45, 25, 8, 22, 23, 24, 48];
pub const VOICE_CHAT: &[u32] = &[11, 14, 15, 6, 18, 37, 17, 13, 52, 16, 12, 46, 49];
pub const EVENTS: &[u32] = &[44, 33];
pub const APPS: &[u32] = &[31, 39, 50];
