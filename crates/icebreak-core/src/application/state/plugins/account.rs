//! A plugin's calls about the account itself that Discord or Spotify answer:
//! (the behaviour is in the plugins area; this file holds the types)

use super::*;
use crate::chat::{DiscordCommand, PluginAsk};
use crate::plugins::state::AppCall;

/// The activity a plugin shows on the account, for the window to say so.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActivityShown {
    pub plugin: PluginId,
    /// The plugin's name.
    pub by: String,
    /// The activity's own name.
    pub name: String,
}

/// A plugin recording the microphone, as the red bar names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordingShown {
    pub plugin: PluginId,
    /// The plugin's name.
    pub by: String,
    /// When it started, in Unix milliseconds, for the bar's clock.
    pub since_ms: u64,
}

/// Only the matching account reply may change what the window shows.
pub struct PendingActivity {
    pub plugin: PluginId,
    pub call: u64,
    pub name: Option<String>,
}
