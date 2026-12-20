use super::*;

/// `plugin.call`: a call into another plugin's export.
///
/// Only along a declared dependency edge. That is what makes a loop of calls
/// impossible, and so what lets a call wait for its answer without any risk of
/// two plugins each waiting on the other: the caller declares the callee, the
/// callee can't declare the caller, and the parent refuses a call that comes
/// back around with the chain that would have made the loop.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginCall {
    /// The plugin called, which the caller's manifest must declare.
    pub plugin: PluginId,
    /// The export on the callee's module to call.
    pub function: String,
    /// What the export is given, base64, because a payload isn't always text.
    #[serde(default)]
    pub args_base64: String,
}

/// `plugin.call`'s answer: what the export returned, base64, or nothing when it
/// returned nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginAnswer {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer_base64: Option<String>,
}

/// `plugin.publish`: bytes for whoever subscribed to a topic, delivered as they
/// are made and never waited on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PluginPublish {
    pub topic: String,
    #[serde(default)]
    pub payload: Value,
}

/// `plugin.subscribe`: start or stop hearing a topic, as a topic event in the
/// next `ib_event` batch.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginSubscribe {
    pub topic: String,
    /// `true` leaves the topic instead of joining it.
    #[serde(default)]
    pub cancel: bool,
}

/// `settings.get`: one of the plugin's settings, as the person set it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingGet {
    pub key: String,
}

/// What `settings.on_change` answers when the person changes a setting, or uses
/// a widget one of them draws.
///
/// A plugin asks once — `settings.on_change` is answered `pending`, so that no
/// instance waits on a person — and every change afterwards arrives as the
/// answer to that call, in the guest's next event batch. A running instance
/// hears of a change without a restart; one that isn't running reads the values
/// with `settings.get` when it next starts, so nothing is kept for it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsNews {
    /// The settings whose values changed, with the values they hold now.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub changed: BTreeMap<String, Value>,
    /// The widget input that arrived, when one did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub widget: Option<WidgetInput>,
}

/// One widget's input, for a widget setting the plugin draws.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WidgetInput {
    /// The setting whose widget it was.
    pub setting: String,
    /// The widget the plugin named in the tree it drew.
    pub id: String,
    /// What the person did with it, as the widget's own value.
    pub value: String,
}

/// `app.version`, `app.locale` and `app.theme_mode`'s answer: each gives the
/// whole of what Icebreak is, so a plugin asks once and keeps it.
/// `messages.send`: a message the plugin wants sent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SendMessage {
    pub room: String,
    pub body: String,
    /// Files from the plugin's folder to send with it, by their paths inside
    /// that folder: `messages.attach` and `fs.folder` or `fs.full`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    /// Files the plugin made, or its package carries: `messages.attach`.
    /// With `files`, at most [`SendMessage::MAX_FILES`] in all.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<Attachment>,
}

impl SendMessage {
    /// The most files one message carries, as Discord's own limit.
    pub const MAX_FILES: usize = 10;
    /// The largest file a plugin sends, by whatever path it comes.
    pub const MAX_FILE_BYTES: u64 = 10 << 20;
}

/// One file a plugin sends with a message: bytes it made, base64, one of its
/// own assets by name, or a body `http.fetch` kept for `http.read` by its
/// `body_id`, and exactly one of them. The name is what Discord shows, a file
/// name and no path.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Attachment {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes_base64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<String>,
    /// A fetched file too large for one answer, as `http.fetch` named it
    /// (`body_id`): sent from where it is kept, never through the plugin, at
    /// most [`SendMessage::MAX_FILE_BYTES`]. The body stays kept for
    /// `http.read` afterwards.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<u64>,
    /// Covered until clicked, as a person's spoiler is.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub spoiler: bool,
}

/// `fs.list`, `fs.stat` and `fs.read`'s subject: a path inside the folder the
/// plugin was given, with `/` between its parts. Empty is the folder itself.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FsPath {
    #[serde(default)]
    pub path: String,
}

/// One entry of `fs.list`, or `fs.stat`'s answer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FsEntry {
    /// Its path inside the folder.
    pub path: String,
    pub dir: bool,
    pub bytes: u64,
    /// When it last changed, in milliseconds since the Unix epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modified: Option<u64>,
}

/// `fs.read`: a piece of one file.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FsRead {
    pub path: String,
    #[serde(default)]
    pub offset: u64,
    /// At most [`FsRead::MAX_BYTES`]; that many when unsaid.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<u64>,
}

impl FsRead {
    /// The most one read answers, so the answer fits one frame as base64.
    pub const MAX_BYTES: u64 = 512 << 10;
}

/// `fs.read`'s answer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FsBytes {
    /// The file's whole length, so a plugin knows when it has read it all.
    pub size: u64,
    pub offset: u64,
    pub bytes_base64: String,
}

/// `fs.write`: one file's contents, or more of them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FsWrite {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes_base64: Option<String>,
    /// Add to the end rather than replace.
    #[serde(default)]
    pub append: bool,
}

/// `fs.thumbnail`: a small picture of one image in the folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FsThumbnail {
    pub path: String,
    /// The longer side, in pixels: 16 to [`FsThumbnail::MAX_SIDE`].
    #[serde(default = "FsThumbnail::default_side")]
    pub size: u32,
}

impl FsThumbnail {
    pub const MAX_SIDE: u32 = 256;
    /// The largest picture file a thumbnail is made from.
    pub const MAX_SOURCE_BYTES: u64 = 32 << 20;

    pub(super) fn default_side() -> u32 {
        128
    }
}

/// `fs.thumbnail`'s answer: a PNG.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Thumbnail {
    pub width: u32,
    pub height: u32,
    pub png_base64: String,
}

/// `net.listen`'s first answer, `pending`, is followed by one answer per
/// request under the same call: an [`Incoming`] each.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Incoming {
    /// The number `net.respond` answers it with.
    pub request: u64,
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
    #[serde(default)]
    pub body_base64: String,
}

/// `net.respond`: the answer to one [`Incoming`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Respond {
    pub request: u64,
    #[serde(default = "Respond::ok")]
    pub status: u16,
    #[serde(default)]
    pub headers: Vec<(String, String)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_base64: Option<String>,
}

impl Respond {
    pub(super) fn ok() -> u16 {
        200
    }
}

/// `net.connect`: a raw connection out, under `net.socket`.
///
/// `tls` wraps it in TLS, checked against the system's roots for `host`;
/// `websocket` makes it a WebSocket at that path (`/` and what follows), over
/// `wss` with `tls` and `ws` without. The first answer says it connected,
/// and every answer after it is a [`SocketNews`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetConnect {
    pub host: String,
    pub port: u16,
    #[serde(default)]
    pub tls: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub websocket: Option<String>,
}

/// `net.send`: bytes, or a WebSocket's text, for one open connection.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetSend {
    pub socket: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_base64: Option<String>,
}

/// `net.close`: one connection, closed from the plugin's side.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetClose {
    pub socket: u64,
}

/// What a connection tells its plugin, as one more answer to `net.connect`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "news")]
pub enum SocketNews {
    /// It is open, to this address.
    Connected { socket: u64, address: String },
    /// Bytes arrived, or for a WebSocket, a binary message.
    Data { socket: u64, data_base64: String },
    /// A WebSocket's text message.
    Text { socket: u64, text: String },
    /// It is closed, and why: the far end, the plugin, a limit or Icebreak.
    Closed { socket: u64, reason: String },
}

/// `window.set_title`: the few words after the window's title, or none to take
/// them away.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowTitle {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suffix: Option<String>,
}

impl WindowTitle {
    /// The most characters a plugin adds to the title.
    pub const MAX_SUFFIX: usize = 32;
}

/// `messages.edit`: a message of the open room, with what it should say.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditMessage {
    pub room: String,
    pub message: String,
    pub body: String,
}

/// `messages.get`'s and the other single-message calls' subject.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageRef {
    pub room: String,
    pub message: String,
}

/// `messages.react`: the emoji to react with, as Discord writes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReactMessage {
    pub room: String,
    pub message: String,
    /// `name:id` or the unicode character; `<:name:id>`, `<a:name:id>` and
    /// `:name:` (a custom emoji the message or the room has) are taken too.
    pub emoji: String,
    /// `true` adds the reaction and leaves one already given, `false` takes
    /// it away and leaves none; without it the call toggles, as a click does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub add: Option<bool>,
}

/// `composer.get_draft` and `composer.set_draft`'s room.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftRequest {
    pub room: String,
    /// What the draft should say, for `composer.set_draft`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    /// For `composer.get_draft`: answer `{ body, caret, selection }` (byte
    /// offsets, the selection `[start, end]` or null) instead of the body
    /// alone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub detail: bool,
}

/// `composer.insert`: text to put after what the person has written.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InsertText {
    pub room: String,
    pub text: String,
}

/// `notify.send`: a line for the person, as the OS notification shows it.
///
/// With `room` or `id`, a click on the notification is the person's: it opens
/// `room` (a conversation this account can see), counts as their gesture for
/// the plugin, and hands the plugin a `clicked` input with `id`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotifySend {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Buttons on the notification, as the system draws them: a press hands
    /// the plugin `clicked` with the button's `id`, a gesture, and opens no
    /// room.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buttons: Vec<NotifyButton>,
}

/// A button on a plugin's notification: its id and its words.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NotifyButton {
    pub id: String,
    pub label: String,
}

impl NotifySend {
    /// How many buttons a notification takes: what notification servers show.
    pub const BUTTONS: usize = 3;
    /// The longest button label, in characters.
    pub const LABEL_CHARS: usize = 32;
}

/// `clipboard.write`: text for the clipboard.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CopyText {
    pub text: String,
}

/// `open.url`: a page for the browser, which Icebreak confirms as it does a
/// link in a message.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenUrl {
    pub url: String,
}

/// `discord.set_status`: the status the account shows, as Discord names it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetStatus {
    /// `online`, `idle`, `dnd` or `invisible`.
    pub status: String,
}

/// `discord.set_custom_status`: the line under the account's name.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetCustomStatus {
    /// Empty clears the text, and with no emoji the status too.
    #[serde(default)]
    pub text: String,
    /// A Unicode emoji, or a custom one's `:name:`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emoji: Option<String>,
    /// Seconds after which it goes; absent keeps it until it's changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clear_after: Option<u64>,
}

/// `discord.set_activity`: whether the game Discord sees this account play
/// shows on it. A plugin's own activity is `activity.set`
/// ([`crate::account::ActivitySet`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetActivity {
    pub enabled: bool,
}

/// How long a mute lasts, as `discord.set_mute` asks for one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mute {
    /// Unmute it.
    Off,
    /// Until it's unmuted.
    Always,
    /// For this many minutes.
    Minutes(u32),
}

/// `discord.set_mute`: a conversation, and how long it stays quiet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetMute {
    pub room: String,
    pub muting: Mute,
}

/// `discord.pause_invites`: a server's invites and direct messages, paused
/// or resumed, for `hours`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PauseInvites {
    pub server: String,
    #[serde(default)]
    pub invites: bool,
    #[serde(default)]
    pub dms: bool,
    /// One of the lengths Discord's own dialog offers.
    #[serde(default)]
    pub hours: u8,
}
