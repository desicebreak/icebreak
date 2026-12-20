//! What crosses the pipe between Icebreak and the plugin helper.
//!
//! These are the payloads of the [`crate::frame`] kinds: the parent asks the
//! helper to run something, the helper reports back, and a guest's host calls
//! travel the other way to be answered by the parent, which holds the token, the
//! network gate and the consent dialogs.
//!
//! A frame's `id` pairs a request with its answer for either direction, so the
//! enums here carry no ids of their own.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::call::{CommandInvocation, CommandOutcome, HostCall, HostReturn};

use crate::code::CodeBlockRequest;

use crate::event::{EventEnvelope, TopicEvent};

use crate::hook::{HookOutcome, HookRequest};

use crate::identity::{Identity, IdentityRequest};

use crate::ids::PluginId;

mod decorate_request;
mod decoration;
mod inline_picture;

pub use decorate_request::*;
pub use decoration::*;
pub use inline_picture::*;

/// Where a plugin stands, as the page shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginStatus {
    /// Files on disk; nothing in memory.
    Installed,
    /// A registry entry in the parent; the helper needn't be running.
    Enabled,
    /// An instance in the helper.
    Active,
    /// It trapped, ran out of memory or missed a deadline, and will be
    /// re-instantiated on its next trigger.
    Faulted { reason: String, memory_pages: u32 },
    /// Three strikes in a minute: it stays off until the person enables it.
    Suspended { reason: String },
}

/// Why an instance was discarded.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FaultKind {
    /// The guest raised an unhandled runtime error.
    Trap,
    /// It went past its memory limit, so the instance is discarded.
    OutOfMemory,
    /// It ran past its deadline and was cancelled.
    Deadline,
    /// The module didn't compile or initialize.
    BadModule,
    /// `ib_activate` failed or ran late.
    ActivateFailed,
    /// Its answers weren't the shape the ABI says.
    BadAnswer,
}

/// What went wrong, in words a person can read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fault {
    pub kind: FaultKind,
    pub reason: String,
}

/// One line of a plugin's log, ring-buffered in its registry entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogRecord {
    pub level: LogLevel,
    pub target: String,
    pub message: String,
    /// Milliseconds since the Unix epoch.
    pub at: u64,
}

/// The levels a guest's log lines are kept at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogLevel {
    Error,
    Warn,
    Info,
    Debug,
    Trace,
}

/// What to load before activating a plugin: the fields [`ToHelper::Load`]
/// carries, for the one request that both loads and activates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Activation {
    pub entry: PathBuf,
    pub memory_pages: u32,
    /// What the plugin's last `ib_deactivate` handed on, when it is being
    /// replaced rather than loaded for the first time: the state crosses the
    /// swap, so an update doesn't cost the plugin's memory of where it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    /// Whether the plugin sits in a hook chain (`message.pre_send` and the
    /// rest): its instance is then kept rather than evicted as idle, because a
    /// hook answers inside tens of milliseconds and a fresh instance, its
    /// `ib_activate` and its reads of its settings would spend them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hooks: bool,
}

/// The parent's request to the helper.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ToHelper {
    /// The first frame: which API this parent speaks.
    Hello { api: u32 },
    /// What the person allows the helper: its whole memory budget and how long
    /// an instance may sit without a call before it is evicted, as
    /// [`crate::limits::Limits`] names them.
    ///
    /// It is sent once after [`FromHelper::Ready`] and again whenever the
    /// person changes either number, with frame id `0` and no answer: the
    /// helper applies what it is given and says nothing. Both fields are meant
    /// to be [`crate::limits::MEMORY_BUDGETS`] and [`crate::limits::IDLE_MINUTES`]
    /// steps, and one that isn't is snapped to the nearest step rather than
    /// refused.
    Limits { memory_mib: u32, idle_minutes: u32 },
    /// Load a module and its limits, without activating it.
    Load {
        plugin: PluginId,
        entry: PathBuf,
        memory_pages: u32,
    },
    /// Drop an instance, keeping nothing.
    Unload { plugin: PluginId },
    /// A plugin's settings, and its storage when the helper answers its reads:
    /// sent before a module is handed over and again on each change of a
    /// setting, so `settings.get`, `storage.get` and `storage.list` are
    /// answered in the helper at once instead of after a round trip.
    Kept {
        plugin: PluginId,
        settings: serde_json::Map<String, serde_json::Value>,
        /// None when the plugin may not keep anything, or keeps more than
        /// one frame carries.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        storage: Option<std::collections::BTreeMap<String, serde_json::Value>>,
    },
    /// Load this plugin's module if the helper hasn't been given it, then call
    /// `ib_activate`: one request for the whole phase.
    ///
    /// It is one request and not a `Load` followed by an `Activate` because the
    /// two are one phase. Between them the helper holds a module with no
    /// instance, which looks exactly like an idle plugin, and on a busy machine
    /// it left in that gap — the activation that arrived a moment later found a
    /// closed pipe, and the parent waited out its deadline. `load` is `None` for
    /// a module the helper already has.
    Activate {
        plugin: PluginId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        load: Option<Activation>,
    },
    /// Call `ib_deactivate`, which may hand state to the next activation.
    Deactivate { plugin: PluginId },
    /// Run an instance again with nothing new: an eviction clock's trigger.
    Kick {
        plugin: PluginId,
        /// The timer that fired, by the tag the plugin gave it, which the
        /// batch names under `timers`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timer: Option<String>,
    },
    /// A batch of events, already filtered and serialized.
    Event {
        plugin: PluginId,
        events: Vec<EventEnvelope>,
        /// What other plugins published to this one's topics, in the same call:
        /// a subscriber handles both in one `ib_event`.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        topics: Vec<TopicEvent>,
    },
    /// One hook, for the whole chain at once: the helper runs it as a single
    /// exchange, in this order, rather than one round trip per plugin.
    Hook {
        chain: Vec<PluginId>,
        /// Message interceptors the user has allowed to stop the chain.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        blockers: Vec<PluginId>,
        request: HookRequest,
    },
    /// A command the person typed, with its options.
    Command {
        plugin: PluginId,
        command: CommandInvocation,
    },
    /// One export of one plugin, called on behalf of another: `plugin.call`.
    ///
    /// It is a request of its own rather than a guest's call answered by the
    /// parent, because running it is the helper's to do: the callee's instance
    /// lives here, and the answer has to be its export's.
    Invoke {
        plugin: PluginId,
        /// The export on the callee's module, which the helper calls with the
        /// bytes and reads the answer from.
        function: String,
        /// What it is given, base64. A call carries bytes, not JSON, so a
        /// plugin can pass whatever its own pair of plugins agreed on.
        args_base64: String,
    },
    /// Ask a plugin to draw under a message it is on screen for, with
    /// `ib_decorate`: the answer is a widget tree, or nothing.
    ///
    /// It is a request rather than a guest call because the parent doesn't ask
    /// the guest anything: the plugin's instance lives here, and the drawing is
    /// its export's answer.
    Decorate {
        plugin: PluginId,
        request: DecorateRequest,
    },
    /// Ask a plugin how one person should look, with `ib_identity`: the answer
    /// is one [`Identity`], or nothing.
    ///
    /// It is one request per (person, server) and not per message: the parent
    /// keeps the answer, and every surface that shows that person reads it from
    /// there.
    Identity {
        plugin: PluginId,
        request: IdentityRequest,
    },
    /// Ask a plugin to colour one code block on screen, with `ib_code_block`:
    /// the answer is spans that spell the block again.
    CodeBlock {
        plugin: PluginId,
        request: CodeBlockRequest,
    },
    DecorateMember {
        plugin: PluginId,
        request: DecorateMemberRequest,
    },
    /// Something the person did with what this plugin drew, for its
    /// `ib_input`: a menu row it added, a widget it drew in a slot, a notice of
    /// its that was closed.
    ///
    /// There is no answer. A plugin that wants the person to see something says
    /// it the way it always does, with `ui.notice` or by drawing again, and a
    /// click that answered into thin air would be an answer nobody reads. It is
    /// still a request and not a call because the instance is the helper's: the
    /// parent turns the person's click into this, and the helper runs the
    /// export.
    Input { plugin: PluginId, input: InputEvent },
    /// The answer to a guest's host call.
    Return {
        plugin: PluginId,
        call: u64,
        answer: HostReturn,
    },
    /// Evict now: the idle clock ran out or the memory budget is full.
    Evict { plugin: PluginId },
    /// The parent is going away; exit.
    Shutdown,
}

/// What the person did with something a plugin drew, as `ib_input` is given it.
///
/// The names and values are the interface's own: `slot` is a slot's id, `id` is
/// a widget's, `target` is what a menu row was clicked on, and `subject` is what
/// a widget was drawn on. A plugin compares them with what it declared.
///
/// ```json
/// { "kind": "menu", "action": "wave", "target": "com.example.someone" }
/// { "kind": "widget", "slot": "composer", "id": "shout", "value": "", "subject": "1234" }
/// { "kind": "dismissed", "slot": "toast" }
/// { "kind": "clicked", "from": "notification", "id": "reminder-4" }
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum InputEvent {
    /// A menu row the plugin added was chosen.
    Menu {
        /// The row's `action`, as the manifest declares it.
        action: String,
        /// What the menu was about, by the id every surface sends of it
        /// (`docs/plugins/abi.md`, "Ids"): a person's, a conversation's, a
        /// server's, a message's, an emoji's `name:id`.
        target: String,
        /// The conversation open when the row was chosen, so a plugin started
        /// by the click knows where the person is.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        room: Option<String>,
        /// For an emoji's menu: the emoji the target names, with its picture.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        emoji: Option<crate::shapes::EmojiView>,
    },
    /// A widget the plugin drew was clicked or changed.
    Widget {
        /// The slot it was drawn in.
        slot: String,
        /// The widget's own id.
        id: String,
        /// Its value after the change: a toggle's `true` or `false`, a select's
        /// option, an input's text, a slider's number, a link's own value, and
        /// nothing for a button.
        value: String,
        /// What it was drawn on: the message, or the open conversation.
        subject: String,
    },
    /// A notice or toast the plugin drew was closed, so it is leaving the
    /// screen.
    Dismissed {
        /// The slot it was in.
        slot: String,
    },
    /// The person pressed the keys they bound to one of the plugin's keybind
    /// actions. Which keys is theirs and is never said.
    Keybind {
        /// The action, as the manifest's `keybinds` names it.
        action: String,
    },
    /// The plugin's overlay is due its next frame, at the pace it asked for:
    /// the time, where the pointer is over the window, and the window's size,
    /// in the window's logical pixels.
    OverlayFrame {
        at_ms: u64,
        /// None while the pointer is outside the window.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pointer: Option<(i32, i32)>,
        width: u32,
        height: u32,
    },
    /// A sprite of its overlay that it made `clickable` was clicked.
    OverlayClick { id: String },
    /// The person clicked the plugin's own toast or OS notification that
    /// named a `room` or an `id`: `from` is `toast` or `notification`, and
    /// `id` is the one it was given (empty when it named only a room). The
    /// click is the person's gesture for the plugin.
    Clicked { from: String, id: String },
    /// The person clicked a channel or DM row of the sidebar in one of the
    /// ways the manifest's `row_clicks` takes: Icebreak didn't open the room,
    /// and the plugin does what it means. `click` is `ctrl`, `shift`, `alt`,
    /// `ctrl+shift` or `middle`. It is the person's gesture.
    RowClick { room: String, click: String },
    /// The person dragged a channel, thread or DM row of the sidebar onto a
    /// drop zone the manifest's `row_drags` names, and let go: `zone` is
    /// `beside` (the conversation's right half). Icebreak did nothing else
    /// with it; it is the person's gesture, so the plugin may answer with
    /// `ui.open_beside`.
    RowDrop { room: String, zone: String },
    /// The person clicked a tab of the plugin's strip (`ui.set_tabs`), or
    /// a bookmark under it when `bookmark` is true. The window opened the
    /// tab's room already unless the strip said `opens_rooms: false`. It is
    /// the person's gesture.
    TabSelect {
        id: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        bookmark: bool,
    },
    /// The person closed a tab: its close button or a middle click. The
    /// strip keeps the tab until the plugin sets the strip again without it.
    /// A gesture.
    TabClose { id: String },
    /// The person dragged a tab to a new place: `to` is the index it was
    /// dropped at among the tabs, before the strip changes. A gesture.
    TabReorder { id: String, to: usize },
    /// The person clicked the strip's plus button. A gesture.
    TabAdd {},
    /// The person clicked an entry of the plugin's column (`ui.set_column`):
    /// `entry` is `server`, `folder` or `item`, `id` the entry's. A server's
    /// click opened it and a folder's toggled it already; an item's does
    /// nothing but this. A gesture.
    ColumnClick { entry: String, id: String },
}

/// What `ib_decorate` may answer: what to draw under a message, a line beside
/// it, styles over words it already says, and whether the message or its media
/// should be hidden from view.
///
/// A bare widget tree is still an answer, so a plugin that draws and nothing else
/// says what it always said. The object form is for everything else:
///
/// ```json
/// { "hide_media": true }
/// { "hide": true, "tree": { "rows": [] } }
/// { "annotation": { "text": "hello (from French)", "tone": "muted" },
///   "marks": [{ "text": "bonjour", "style": "highlight" }] }
/// ```
///
/// Hiding is display only: nothing is deleted, nothing is sent, and turning the
/// plugin off brings the row back. Both flags need `messages.filter`.
///
/// What none of these can reach is the row's author, its time or Icebreak's
/// own badges: an annotation is a line of its own under the text, a mark only
/// styles words the message already says, and a card is drawn below the
/// message with the plugin's name on it.
/// The most characters a cover's words can have.
pub const BLUR_LABEL_CHARS: usize = 24;

#[cfg(test)]
mod decoration_tests;

#[cfg(test)]
mod tests;
