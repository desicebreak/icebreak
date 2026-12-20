//! What a plugin asks of the network on its own behalf.

use super::*;

/// What a plugin asks of Discord: a command carried out for it, its
/// presence, and its questions.
#[derive(Clone)]
pub enum PluginCommand {
    /// A command a plugin's call made: carried out as any other, its HTTP
    /// requests made for the plugin, so how they meet Discord's rate limits
    /// comes back as [`Event::PluginRate`].
    OnBehalf {
        plugin: String,
        command: Box<Command>,
    },
    /// The activities [`Event::PluginPresence`] asked about, as the plugins
    /// left them, or `None` for them as they were.
    Presence {
        id: u64,
        activities: Option<serde_json::Value>,
    },
    /// Something a plugin asked that Discord or Spotify answers; see
    /// [`PluginAsk`].
    Ask {
        plugin: String,
        call: u64,
        ask: Box<PluginAsk>,
    },
}
