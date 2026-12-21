//! What the plugin system tells the application, and what the application
//! tells the plugins.

use icebreak_plugin_api::event::{EventEnvelope, EventKind, Network as PluginNetwork};
use icebreak_plugins::bridge::messages::Notice;
use serde_json::Value;

/// What the plugin system tells the application, arriving as
/// `PluginEvent::News` by the same path as every other event.
#[allow(
    clippy::large_enum_variant,
    reason = "nearly every one is a notice, so boxing it would only add an allocation each"
)]
pub enum News {
    /// From the bridge: a hook's answer, or a plugin's state.
    Notice(Notice),
    /// From a tap: something the plugins subscribed to saw.
    Observed(EventEnvelope),
}

/// One event, with its payload written out here: the bridge hands the same
/// bytes to every subscriber, so this is the only place it's written.
pub fn envelope(
    kind: EventKind,
    network: PluginNetwork,
    room: Option<String>,
    author: Option<String>,
    own: bool,
    payload: Value,
) -> EventEnvelope {
    EventEnvelope {
        kind,
        network,
        at: icebreak_text::clock::now_ms(),
        room,
        author,
        own,
        payload,
    }
}

/// An avatar's address as a plugin is given it: an `https` one only (a
/// Discord CDN address, which an image cell shows through Icebreak's own
/// session), never a Matrix `mxc://` or a local path.
pub fn web_avatar(avatar: Option<&str>) -> Option<String> {
    avatar
        .filter(|url| url.starts_with("https://"))
        .map(str::to_owned)
}

/// The type a file names, from its extension, for the
/// `attachment.pre_upload` chain: the same name the network would guess, said
/// once here so a plugin can decide without reading the file.
pub fn content_type(name: &str) -> Option<String> {
    let extension = name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())?;
    let kind = match extension.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "txt" | "log" => "text/plain",
        "md" => "text/markdown",
        "json" => "application/json",
        "pdf" => "application/pdf",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "zip" => "application/zip",
        _ => return None,
    };
    Some(kind.to_owned())
}
