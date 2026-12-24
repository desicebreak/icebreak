use super::*;

mod keep_body;

/// How a request kept for a consent dialog is let go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Answered {
    /// The person allowed the host: the request is made again, and the gate
    /// finds the answer it was waiting on.
    Allowed,
    /// The person refused it, or nothing will ever answer: the guest is told
    /// why.
    Denied(String),
}

/// The requests waiting on one consent dialog, by the call that asked.
///
/// A person is asked about one host at a time, so the answers all share one
/// dialog: the tasks that asked are woken by the one answer it gives.
pub(super) type Waiting = Vec<tokio::sync::oneshot::Sender<Answered>>;

/// The pictures each plugin handed its overlay, each under its `held:<n>`
/// name, oldest first.
pub(super) type HeldPictures = BTreeMap<PluginId, Vec<(String, Arc<[u8]>)>>;

/// What both threads of the plugin system read: the application's thread and
/// the supervisor's.
pub(crate) struct Shared {
    pub(super) registry: RwLock<Registry>,
    pub(super) store: Mutex<Store>,
    /// The summary of [`Registry::summary`], kept as plain flags because the
    /// send and event paths read them on every message.
    pub(super) enabled: AtomicBool,
    pub(super) wanted: AtomicU64,
    pub(super) intercepts: AtomicBool,
    pub(super) intercepts_edits: AtomicBool,
    pub(super) intercepts_typing: AtomicBool,
    pub(super) intercepts_uploads: AtomicBool,
    pub(super) ranks_switcher: AtomicBool,
    /// Whether an enabled plugin draws under messages, which a row asks before
    /// it costs one call per message on screen.
    pub(super) decorates: AtomicBool,
    /// Whether an enabled plugin badges people in the member list, which the
    /// list asks before it costs one call per row.
    pub(super) decorates_members: AtomicBool,
    /// How many enabled plugins with a module badge people in the member list.
    pub(super) member_decorator_count: std::sync::atomic::AtomicUsize,
    /// Whether an enabled plugin says how people look, which a profile asks
    /// before it costs one answer per person.
    pub(super) identifies: AtomicBool,
    /// Whether an enabled plugin keeps deleted messages visible, which is the
    /// only reason the timeline merges what a backend dropped.
    pub(super) retains: AtomicBool,
    /// Whether an enabled plugin colours code blocks, which a row asks before
    /// it reads its own markdown for fences.
    pub(super) colours_code: AtomicBool,
    /// What each plugin answered about the messages on screen, so a row that
    /// comes back into view isn't asked about again.
    pub(super) decorated: Mutex<decorate_cache::DecorateCache>,
    /// In-flight member decoration requests keyed by (plugin, member).
    pub(super) member_asked:
        Mutex<std::collections::HashMap<(PluginId, String), (String, Instant)>>,
    /// The powerful tier's switch and the person's answers (`powerful.rs`).
    pub(crate) powerful: Arc<icebreak_plugins_store::powerful::Powerful>,
    /// The powerful questions on screen now, so a plugin that calls again
    /// while the person reads one doesn't stack another.
    pub(super) powerful_asked:
        Mutex<BTreeMap<(PluginId, Capability), icebreak_plugins_store::powerful::Scope>>,
    /// Each plugin's `net.listen` endpoint, while it serves.
    pub(super) endpoints: Mutex<BTreeMap<PluginId, icebreak_plugins_store::listen::Endpoint>>,
    /// The requests an endpoint is waiting on the plugin to answer.
    pub(super) answers: Mutex<
        BTreeMap<
            (PluginId, u64),
            tokio::sync::oneshot::Sender<icebreak_plugins_store::listen::Reply>,
        >,
    >,
    /// The calls waiting on a powerful question the person hasn't answered:
    /// each goes ahead when they say yes, and is refused when they say no.
    pub(super) powerful_waiting: Mutex<Vec<(PluginId, Capability, u64, HostCall)>>,
    /// Each plugin's `net.socket` connections, by the socket's number.
    pub(super) sockets:
        Mutex<BTreeMap<PluginId, BTreeMap<u64, icebreak_plugins_store::socket::Handle>>>,
    /// The next socket's number, which is never reused in a session.
    pub(super) next_socket: AtomicU64,
    /// When each plugin last sent as an agent, for its rate.
    pub(super) agent_sends: Mutex<BTreeMap<PluginId, Vec<Instant>>>,
    /// The picture store `media.get` reads, once the application has installed
    /// it: the parent never fetches a picture for a plugin, so a build without
    /// it answers `unsupported`.
    pub(super) pictures: Mutex<Option<Arc<dyn icebreak_plugins_store::media::Pictures>>>,
    /// When the person last asked each plugin for something: its command,
    /// its menu row, a widget it drew. A send, an edit or a navigation stands
    /// behind that plugin's own gesture and no other's.
    pub(super) gestures: icebreak_plugins_store::permissions::Gestures,
    /// When this session started, and the plugins that opened a room since
    /// without a click under `startup.open`: once each, in the first minute.
    pub(super) startup_opens: Mutex<(Instant, Vec<PluginId>)>,
    /// When each plugin was last in a `message_pre_send` chain: the person
    /// sending is a gesture for editing, deleting and reacting to their own
    /// messages.
    pub(super) sent_through: icebreak_plugins_store::permissions::Gestures,
    /// When each plugin last sent a message, for the 5-per-10-s the plan puts
    /// on `messages.send`.
    pub(super) sends: Mutex<BTreeMap<PluginId, Vec<Instant>>>,
    /// When each plugin last posted desktop notifications, inside
    /// [`NOTIFY_WINDOW`]: what `may_notify` counts.
    pub(super) alerts: Mutex<BTreeMap<PluginId, Vec<Instant>>>,
    /// Why plugins are off, when they are.
    pub(super) off: Mutex<Option<String>>,
    /// The one place a plugin's HTTP request can be made, once the application
    /// has installed it; nothing here can reach the network without it.
    /// has installed one with a transport.
    pub(super) gate: Mutex<Option<Arc<icebreak_plugins_store::network::NetworkGate>>>,
    /// The `http.fetch` calls kept waiting on a consent dialog, per plugin and
    /// host. The person's answer is what lets them go: the task that made the
    /// request is still holding it, and makes it again once this says yes.
    pub(super) held: Mutex<BTreeMap<(PluginId, String), Waiting>>,
    /// Whether the helper binary is where [`icebreak_plugins_spawn::program`] looks for it.
    pub(super) helper_installed: bool,
    /// The helper's process id while it runs, and 0 when none does.
    pub(super) helper: AtomicU32,
    /// What the last helper said of its OS sandbox in its `Ready`: 0 while
    /// none has started this session, 1 when it was complete, 2 when a part
    /// was missing. It outlives the helper, as the page's Advanced dialog
    /// reads it whether or not one runs now.
    pub(super) sandbox: std::sync::atomic::AtomicU8,
    /// The same `Ready`, written out for a person to read and send back: the
    /// parts that are on and why a part is off. Empty until a helper starts.
    pub(super) sandbox_report: Mutex<String>,
    /// What the person allows the helper: its whole memory budget and how long
    /// an instance may sit without a call. The pair a helper is given on its
    /// `Ready` is read from here, so a change made while one was starting
    /// reaches it too.
    pub(super) limits: Mutex<limits::Limits>,
    /// What the application knows, which the reads answer from: a host call
    /// is answered in this task, not on the thread that holds the state.
    pub(super) world: Arc<dyn World>,
    /// The files `attachment_pre_upload` holds while plugins read or replace
    /// their bytes.
    pub(super) uploads: Mutex<icebreak_plugins_store::uploads::Uploads>,
    /// The toasts `toast_pre_show` holds while the plugins that gate them
    /// answer, by the chain's id; the ids count down from the top so they
    /// never meet the supervisor's.
    pub(super) toasts: Mutex<BTreeMap<u64, super::session_slots::HeldToast>>,
    pub(super) next_toast: AtomicU64,
    /// Answers too large for one frame, kept on disk for `http.read`: by
    /// number, whose they are, where, how large, and since when.
    pub(super) bodies: Mutex<BTreeMap<u64, KeptBody>>,
    /// The overlay frames sent and not yet answered with `overlay.set`, by
    /// plugin, so a slow plugin is paced by its own answers.
    pub(super) overlay_waiting: Mutex<BTreeMap<PluginId, Instant>>,
    /// Plugins that stopped (turned off, uninstalled, suspended): what one
    /// still has in flight (an overlay frame, a tree, a toast) is dropped
    /// instead of drawn after the interface cleared it, until it is turned on
    /// or started again.
    pub(super) silenced: Mutex<std::collections::BTreeSet<PluginId>>,
    /// Pictures a plugin handed over with `overlay.picture`, by plugin, each
    /// under the name its sprites use, oldest first.
    pub(super) overlay_pictures: Mutex<HeldPictures>,
    /// What each plugin's `sounds.replace` set while it runs, by event: gone
    /// when it stops, as what it drew is.
    pub(super) runtime_sounds:
        Mutex<BTreeMap<PluginId, BTreeMap<String, super::supervisor_account::Replaced>>>,
    pub(super) next_body: AtomicU64,
    /// The sign-ins waiting for a service's server to hand a token back.
    pub(super) oauth_returns: icebreak_plugins_store::oauth::Returns,
    /// What each plugin's code costs, as the helper measures it: kept here
    /// rather than in the registry, which is read again from disk on an
    /// install, so the numbers last the session.
    pub(crate) usage: Mutex<BTreeMap<PluginId, icebreak_plugins_store::usage::Usage>>,
    /// How each plugin's Discord requests met Discord's limits (`rates.rs`).
    pub(crate) rates: Mutex<icebreak_plugins_store::rates::Rates>,
    pub(super) wake: Arc<dyn Fn(Notice) + Send + Sync>,
}

/// One large answer's body, kept for its plugin to read.
pub(crate) struct KeptBody {
    pub(super) plugin: PluginId,
    pub(super) path: std::path::PathBuf,
    pub(super) bytes: u64,
    pub(super) at: Instant,
    /// A recording's length in milliseconds and its waveform, which make it
    /// one `messages.voice` can send.
    pub(super) voice: Option<(u64, String)>,
    /// A file the person picked for `files.open`, kept for the session.
    pub(super) held: bool,
}

/// How long a large answer's body is kept unread.
const KEEP_BODY: std::time::Duration = std::time::Duration::from_secs(10 * 60);

/// The most one plugin's unread answers may hold on disk, and the most all of
/// them may: past either the oldest unread answer goes, so a plugin fetching
/// large files in a loop can't fill the disk inside the ten minutes. A
/// recording and a file the person picked are theirs to keep and don't count.
pub(crate) const KEPT_BODIES_PLUGIN: u64 = 64 << 20;

pub(crate) const KEPT_BODIES_ALL: u64 = 256 << 20;
