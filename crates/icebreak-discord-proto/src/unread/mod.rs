//! Which channels have unread messages and mentions, kept the way Discord's
//! clients keep it: Discord stores only the last read message per channel,
//! and clients compare it with each channel's last message themselves.
//! See <https://docs.discord.food/topics/read-state>.

use std::{collections::HashMap, sync::Arc};

use serde_json::Value;

use crate::{
    event::Event,
    message::{iso_ms, snowflake_at},
    notifications::{Level, Notifications},
    ready::{Access, Channel, PRIVATE, Thread},
};

mod from_ready;

#[derive(Clone, Copy, Default, serde::Serialize, serde::Deserialize)]
struct Read {
    /// The last read message's snowflake.
    last: u64,
    mentions: u64,
}

/// What [`Unreads`] keeps on disk beside `ClientState`, so a partial READY
/// can omit unchanged read states, notification settings and channel heads.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct SavedUnreads {
    #[serde(default)]
    last_messages: HashMap<String, u64>,
    #[serde(default)]
    reads: HashMap<String, Read>,
    #[serde(default)]
    joined: HashMap<String, u64>,
    #[serde(default)]
    settings: HashMap<String, Notifications>,
    #[serde(default)]
    default_levels: HashMap<String, Level>,
}

#[derive(Default)]
pub struct Unreads {
    /// Each channel's newest message.
    last_messages: HashMap<String, u64>,
    reads: HashMap<String, Read>,
    /// When this account joined each server, as a snowflake. Channels it never
    /// read count as read up to then, as in Discord's clients.
    joined: HashMap<String, u64>,
    /// Notification settings by server, [`PRIVATE`] for DMs; each shared
    /// with the snapshots that publish it until Discord changes it.
    settings: HashMap<String, Arc<Notifications>>,
    /// Each server's default notification level, for accounts that kept it.
    default_levels: HashMap<String, Level>,
}

/// Discord sends some lists as `{"entries": [...]}` with versioning capabilities.
fn entries(value: &Value) -> impl Iterator<Item = &Value> {
    value
        .as_array()
        .or_else(|| value["entries"].as_array())
        .into_iter()
        .flatten()
}

fn snowflake(value: &Value) -> Option<u64> {
    value.as_str()?.parse().ok()
}

/// Now, in Unix milliseconds, for whether a mute is still in force.
fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[cfg(test)]
mod tests;
