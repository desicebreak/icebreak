//! Calls a guest makes to Icebreak, and the answers it gets.
//!
//! The guest has one host function, `icebreak.call`, and one fire-and-forget
//! `icebreak.post`; the method is a name inside the payload. A method this build
//! doesn't know answers [`HostReturn::Unsupported`], so a plugin can feature-
//! detect instead of failing to link, and adding a method never changes the
//! ABI.
//!
//! The typed payloads below cover the calls the runtime implements first. The
//! rest are named here so plugins can feature-detect them from the beginning;
//! a call to one before it exists gets `Unsupported`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use serde_json::Value;

use crate::ids::PluginId;

// Round 14b's payloads, kept in a file of their own.
mod more;

pub use more::*;

mod add_emoji;
mod media_get;
mod plugin_call;
mod server_view;

pub use add_emoji::*;
pub use media_get::*;
pub use plugin_call::*;
pub use server_view::*;

/// The method names a guest may call.
pub mod method;

/// One host call, as it crosses the pipe.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HostCall {
    /// The method name, one of [`method`].
    pub method: String,
    /// The method's payload, which each method defines.
    #[serde(default)]
    pub payload: Value,
}

impl HostCall {
    pub fn new(method: &str, payload: impl Serialize) -> Result<Self, serde_json::Error> {
        Ok(HostCall {
            method: method.to_owned(),
            payload: serde_json::to_value(payload)?,
        })
    }

    /// The payload as its typed form.
    pub fn parse<T: serde::de::DeserializeOwned>(&self) -> Result<T, serde_json::Error> {
        T::deserialize(&self.payload)
    }
}

/// What a guest is given back for a host call.
///
/// The guest's host function is synchronous, so a call that waits on a person
/// answers [`HostReturn::Pending`] at once and is completed by a later event
/// with the same `tag`; nothing is held open while a dialog is up.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostReturn {
    /// The method ran; its payload is the method's own answer.
    Ok(Value),
    /// This build doesn't have this method.
    Unsupported,
    /// Icebreak refused it: a missing capability, a host not granted, a cap
    /// reached. `reason` is written for a person to read.
    Denied { reason: String },
    /// The answer is coming as a later event tagged with this value.
    Pending { tag: String },
    /// The call was understood and failed.
    Error { message: String },
}

impl HostReturn {
    /// The value of an [`HostReturn::Ok`], for callers that only expect one.
    pub fn ok_value(self) -> Option<Value> {
        match self {
            HostReturn::Ok(value) => Some(value),
            _ => None,
        }
    }

    /// Whether this answer needs the plugin to wait.
    pub fn is_pending(&self) -> bool {
        matches!(self, HostReturn::Pending { .. })
    }
}

/// `storage.set`: the value is the plugin's own JSON.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageSet {
    pub key: String,
    pub value: Value,
}

/// `storage.get`: `None` in the answer when the key isn't there.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageGet {
    pub key: String,
}

/// `storage.list`: every key the plugin holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageList {
    #[serde(default)]
    pub prefix: String,
}

/// `http.fetch`: one GET, POST or other request through the network gate.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HttpRequest {
    #[serde(default = "HttpRequest::default_method")]
    pub method: String,
    pub url: String,
    #[serde(default)]
    pub headers: Vec<(String, String)>,
    /// The body, base64, because a body isn't always text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_base64: Option<String>,
    /// Echoed in the answer, and in the `HttpResult` event when the call is
    /// answered later: the plugin's own name for this request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    /// The body is a file `attachment_pre_upload` holds for this plugin,
    /// streamed from disk as it is sent, so a file of any size never crosses
    /// the pipe or sits in memory. Instead of `body_base64`, never with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_upload: Option<UploadBody>,
}

/// `http.fetch`'s `body_upload`: which held file, and whether it goes as the
/// whole body or as one part of a `multipart/form-data` form, as most file
/// hosts take one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UploadBody {
    /// The `upload` the hook's subject named.
    pub upload: u64,
    /// The file the plugin wrote with `uploads.write`, rather than the one
    /// the person picked.
    #[serde(default)]
    pub replacement: bool,
    /// Send it inside a form, with the boundary and the `Content-Type` made
    /// here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub form: Option<UploadForm>,
}

/// A `multipart/form-data` form around a held file: its own field, and the
/// text fields before it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UploadForm {
    /// The file's field name, `file` unless given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    /// The file name the form gives, the upload's own unless given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filename: Option<String>,
    /// The file part's type, `application/octet-stream` unless given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_type: Option<String>,
    /// Text fields, in order, before the file.
    #[serde(default)]
    pub fields: Vec<(String, String)>,
}

/// `microphone.start`: a recording of the microphone, which the person sees
/// being made for as long as it lasts.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MicrophoneStart {
    /// `opus`, the default: Ogg Opus, 48 kHz mono, as Discord's voice
    /// messages are; or `pcm`: a WAV of 16-bit 48 kHz mono samples.
    #[serde(default)]
    pub format: RecordingFormat,
    /// Stops by itself after this many seconds; it runs until stopped when
    /// left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_seconds: Option<u32>,
}

/// What a recording is written as.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordingFormat {
    #[default]
    Opus,
    Pcm,
}

/// `microphone.start`'s answer, once the recording ended: stopped by the
/// plugin, by the person, or by its length.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recorded {
    /// What `microphone.read` and `messages.voice` name it by.
    pub recording: u64,
    pub format: RecordingFormat,
    pub duration_ms: u64,
    /// The file's size.
    pub bytes: u64,
    /// Its loudness, one byte a point, a point per 100 ms and at most 256,
    /// base64: Discord's voice message waveform.
    pub waveform: String,
    /// `plugin`, `person` or `length`: who stopped it.
    pub stopped_by: String,
}

/// `messages.voice`: a recording sent as a voice message.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VoiceSend {
    pub room: String,
    pub recording: u64,
}

/// `overlay.set`: what the plugin's layer over the window shows now, and how
/// often it wants to be asked for the next frame.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OverlaySet {
    #[serde(default)]
    pub sprites: Vec<OverlaySprite>,
    /// Frames a second it is asked for, 1 to [`OverlaySet::MAX_FPS`], as
    /// `overlay_frame` inputs; 0, the default, asks for none, and a layer that
    /// doesn't move costs nothing at all.
    #[serde(default)]
    pub fps: u8,
    /// Whether a frame is also sent when the pointer moves over the window,
    /// at any pace and at none: a cat that sits still until the pointer
    /// moves costs nothing while it sits.
    #[serde(default)]
    pub pointer: bool,
}

impl OverlaySet {
    /// The display's own pace at most: a frame more often than the screen
    /// shows one is never seen.
    pub const MAX_FPS: u8 = 60;
    /// The most sprites one layer draws.
    pub const MAX_SPRITES: usize = 64;
}

/// `overlay.picture`: a picture from bytes the plugin holds (a sheet the
/// person chose, one it fetched or kept), answered `{ "image": "held:<n>" }`,
/// the name a sprite's `image` then uses.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OverlayPicture {
    pub bytes_base64: String,
}

impl OverlayPicture {
    /// The largest picture, decoded whole to draw.
    pub const MAX_BYTES: usize = 8 << 20;
    /// How many one plugin holds; a new one past it lets the oldest go.
    pub const MAX_HELD: usize = 16;
}

/// One picture on the layer, from the plugin's own picture assets or one it
/// handed over with `overlay.picture`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OverlaySprite {
    /// The plugin's name for it, which a click names.
    pub id: String,
    /// A picture asset of its package, by name, or a `held:<n>` name
    /// `overlay.picture` answered.
    pub image: String,
    /// Where its top left is, in the window's logical pixels.
    pub x: f32,
    pub y: f32,
    /// Its size on screen; the picture's (or the crop's) own when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f32>,
    /// The part of the picture to show, in its own pixels, for a sheet of
    /// frames: `[x, y, width, height]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crop: Option<[u32; 4]>,
    /// 0 to 1; 1 when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f32>,
    /// Whether a click on it reaches the plugin, as `overlay_click`, rather
    /// than passing through to what is under it, as every other sprite's and
    /// the rest of the layer's do.
    #[serde(default)]
    pub clickable: bool,
}

/// `uploads.read`: a piece of the held file, from `offset`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UploadRead {
    pub upload: u64,
    #[serde(default)]
    pub offset: u64,
    /// At most [`UploadRead::MAX_PIECE`], which is also the default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<u32>,
    /// The plugin's written file, rather than the person's.
    #[serde(default)]
    pub replacement: bool,
}

impl UploadRead {
    /// The most one read answers: a frame's worth once it is base64.
    pub const MAX_PIECE: u32 = 512 * 1024;
}

/// `uploads.read`'s answer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UploadPiece {
    pub data_base64: String,
    pub offset: u64,
    /// The whole file's size.
    pub bytes: u64,
    /// Whether this piece reaches its end.
    pub eof: bool,
}

/// `uploads.write`: the next piece of the file that goes in place of the
/// person's, at `offset`, which is where the last piece ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UploadWrite {
    pub upload: u64,
    #[serde(default)]
    pub offset: u64,
    pub data_base64: String,
}

/// `uploads.finish`: what goes, once the plugin is done with a file it held.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UploadFinish {
    pub upload: u64,
    pub send: UploadSend,
    /// A new name for what goes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Text put into the composer where the person is writing: a link to the
    /// file on the plugin's own host, say, when nothing goes to Discord.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub insert: Option<String>,
}

/// Which file goes with the message, if any.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UploadSend {
    /// The person's file, as they picked it.
    Original,
    /// The file the plugin wrote with `uploads.write`.
    Replacement,
    /// Nothing: the file stays off the message.
    Nothing,
}

impl HttpRequest {
    fn default_method() -> String {
        "GET".to_owned()
    }

    /// A GET, with nothing else set.
    pub fn get(url: impl Into<String>) -> Self {
        HttpRequest {
            method: "GET".to_owned(),
            url: url.into(),
            headers: Vec::new(),
            body_base64: None,
            tag: None,
            body_upload: None,
        }
    }
}

/// `http.fetch`'s answer: the head as it arrived, with the body streamed to a
/// file the helper reads in chunks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HttpResponse {
    pub status: u16,
    #[serde(default)]
    pub headers: Vec<(String, String)>,
    /// The final URL, after redirects.
    pub url: String,
    pub bytes: u64,
    /// The body, base64, when it fit in one answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_base64: Option<String>,
    /// A body too large for one answer is kept on disk under this number,
    /// and read a piece at a time with `http.read`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_id: Option<u64>,
}

/// `http.read`: a piece of a large answer's body, from `offset`. Its answer is
/// an [`UploadPiece`]'s shape.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BodyRead {
    pub body: u64,
    #[serde(default)]
    pub offset: u64,
    /// At most [`UploadRead::MAX_PIECE`], which is also the default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<u32>,
}

/// `timers.after` and `timers.every`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimerRequest {
    /// Milliseconds; a repeating timer is at least
    /// [`crate::limits::MIN_TIMER_INTERVAL_MS`].
    pub interval_ms: u64,
    /// The plugin's name for this timer. It is kept for the plugin's own
    /// bookkeeping and not sent back: a timer that fires arrives as an empty
    /// event batch, which is the only thing the guest is told.
    pub tag: String,
}

/// `timers.cancel`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimerCancel {
    pub tag: String,
}

/// Base64, standard alphabet with padding.
///
/// Bodies cross the pipe as JSON, so bytes that aren't text need an encoding:
/// this is the one every plugin kit language has, and it costs a third more than the
/// bytes themselves, which is nothing beside a 1 MiB frame.
pub mod base64;

#[cfg(test)]
mod tests;
