//! What a plugin's calls are limited by.
//! (the behaviour is in the plugins area; this file holds the constants)

/// The largest file a plugin sends with a message: Discord's own cap for an
/// account without Nitro, so what goes is what Discord takes.
pub const PLUGIN_FILE_LIMIT: u64 = icebreak_plugin_api::call::SendMessage::MAX_FILE_BYTES;
