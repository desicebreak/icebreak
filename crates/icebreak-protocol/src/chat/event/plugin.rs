//! What the network and the plugin runtime say to plugins.

/// What the network and the plugin runtime say to plugins, and of them.
pub enum PluginEvent {
    /// The plugin system: a hook's answer or a plugin's state change from the
    /// bridge, or something a tap saw that a plugin subscribed to. It arrives
    /// by the same path as every other event, which is how a held send
    /// completes without anything polling for it.
    News(icebreak_plugin_types::News),
    /// How one Discord request made for a plugin met Discord's rate limits.
    Rate {
        plugin: String,
        note: icebreak_plugin_types::Note,
    },
    /// The Discord session is about to publish these activities on the
    /// account: the plugins' `activity_pre_publish` chain may rewrite them,
    /// answered with [`PluginCommand::Presence`] under `id`.
    Presence {
        id: u64,
        activities: serde_json::Value,
    },
    /// The answer to a [`PluginCommand::Ask`], for the plugin's call.
    Answered {
        plugin: String,
        call: u64,
        answer: icebreak_plugin_api::call::HostReturn,
    },
    /// What the linked Spotify plays, from the song the session shares, for a
    /// plugin's `spotify_state`.
    SpotifyShared(serde_json::Value),
    /// The plugin runtime changed what a plugin draws.
    Slot(icebreak_plugin_types::Output),
}
