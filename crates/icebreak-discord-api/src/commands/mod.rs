//! Apps' commands, as Discord's application command indexes list them: a
//! server's, the DM with a bot's, and those of the apps this account
//! installed for itself. See docs/discord/messages.md, "Apps' commands", and
//! <https://docs.discord.food/interactions/application-commands#application-command-index-object>.
//!
//! An index is fetched only once the person types `/` or opens a menu with
//! Apps (see [`crate::service::Discord::command_index`]), and kept until
//! Discord's client would count it out of date ([`Stale`]): then the next use
//! fetches it again. One that couldn't be had isn't asked for again for
//! [`RETRY_AFTER`]. Nothing here asks ahead or on its own.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::anyhow;

use serde_json::Value;

use tokio::sync::{Mutex, broadcast};

use crate::service::Live;

mod command_index;

pub use command_index::*;
pub use icebreak_model::commands::*;

/// The most indexes kept: a few servers' and DMs' besides this account's.
/// The one used longest ago goes first.
const KEPT: usize = 16;

/// How long an index that couldn't be had isn't asked for again, as
/// Discord's client waits.
pub const RETRY_AFTER: Duration = Duration::from_secs(5);

/// How often an index Discord is still building (a 202) is asked for, and
/// how long apart, as Discord's client asks.
const BUILDING_TRIES: usize = 3;

const BUILDING_WAIT: Duration = Duration::from_secs(5);

#[cfg(test)]
mod tests;
