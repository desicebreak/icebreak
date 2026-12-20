//! What a plugin's calls are limited by.
//! (the behaviour is in the plugins area; this file holds the constants)

/// The largest file a plugin sends with a message: Discord's own cap for an
/// account without Nitro, so what goes is what Discord takes.
pub const PLUGIN_FILE_LIMIT: u64 = icebreak_plugin_api::call::SendMessage::MAX_FILE_BYTES;

/// A message as the timeline names it, `d:<id>` for Discord: the form every
/// payload gives a message in, which a plugin that kept a bare Discord id
/// from an older build still reaches.
pub fn message_item(room: &str, message: &str) -> String {
    if icebreak_model::ids::split_room(room).is_some()
        && !message.is_empty()
        && message.bytes().all(|byte| byte.is_ascii_digit())
    {
        format!("d:{message}")
    } else {
        message.to_owned()
    }
}
