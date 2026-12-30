//! Plugins, as the application has them: the state a session keeps, the bridge
//! to the helper process, and the places the rest of the application asks what
//! the plugins want of it.
//!
//! What a plugin *is* — its manifest, its settings, the store it is installed
//! into, what it may do and reach, and what the Plugins page shows — is
//! `icebreak-plugins`, which knows about plugins and nothing about Icebreak. What
//! is here is the other half: [`state::PluginState`] holds a session's plugins
//! and answers for them, [`world`] hands a plugin the application's own state as
//! the value the wire carries, [`audio`] gives it the sounds and recordings only
//! the application has, and `icebreak_plugins::bridge` runs the helper and its sessions. The two
//! halves are separate crates: the application names the plugin side through
//! `icebreak_plugins_ui` and `icebreak_plugins_store`.
//!
//! Nothing in this half runs while no plugin is enabled:
//! [`state::PluginState`] is `None` in the application's state, and every tap
//! point in the send path, the event path and the menus checks that before it
//! looks at anything else.
//!
//! The parent holds the Discord token, the network stack and the consent
//! dialogs; the helper holds only WebAssembly and its scheduler. A guest's host
//! call therefore crosses the pipe to be answered here.
//!
//! ```text
//! application  ──Action::Plugin──▶  PluginState  ──frames──▶  helper
//!      ▲                                │                        │
//!      └──────Effect::Plugin────────────┘◀───────frames───────────┘
//! ```

pub mod audio;
pub mod dress;
pub mod identity;
pub mod presence;
pub mod recorder;
pub mod retention;
pub mod state;
pub mod tasks;
pub mod world;

pub use state::PluginState;

/// The application's log file, where the helper's own words go: the log is
/// `icebreak-core`'s, which sets it in `icebreak_core::application::install`
/// before a plugin opens.
static LOG_FILE: std::sync::OnceLock<fn() -> Option<std::fs::File>> = std::sync::OnceLock::new();

/// Sets where [`log_file`] finds the log; the first call wins.
pub fn set_log_file(open: fn() -> Option<std::fs::File>) {
    let _ = LOG_FILE.set(open);
}

/// The log file to append the helper's words to, when there is one.
pub fn log_file() -> Option<std::fs::File> {
    LOG_FILE.get().and_then(|open| open())
}

/// The argument that keeps the plugin system off for this run.
pub const NO_PLUGINS: &str = "--no-plugins";

/// What `--help` says about [`NO_PLUGINS`], in the manner of the other flags.
pub const NO_PLUGINS_HELP: &str = "--no-plugins starts without the plugin system for this run, keeping which plugins are enabled for the next.";

/// Whether this run asked for no plugins, from [`parse_no_plugins`].
static ASKED_OFF: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Takes `--no-plugins` out of the arguments Icebreak was started with, and
/// records it: a flag read before anything else is opened can't be left for the
/// window to find, since the window isn't there yet.
///
/// The application asks [`plugins_allowed`] once, at startup, and opens no
/// plugin state when this run asked for none.
pub fn parse_no_plugins(arguments: &mut Vec<String>) -> bool {
    let asked = arguments.iter().any(|argument| argument == NO_PLUGINS);
    arguments.retain(|argument| argument != NO_PLUGINS);
    ASKED_OFF.store(asked, std::sync::atomic::Ordering::Relaxed);
    asked
}

/// Whether a plugin may run in this process at all: false when this run was
/// started with [`NO_PLUGINS`], and true otherwise, whether or not any plugin
/// is enabled.
pub fn plugins_allowed() -> bool {
    !ASKED_OFF.load(std::sync::atomic::Ordering::Relaxed)
}

/// Started with `--no-plugins`, the way back from an interface a plugin
/// made unusable: no plugin's `ui` section applies, and which plugins are
/// enabled stays. [`parse_no_plugins`] reads the flag.
pub fn safe_mode() -> bool {
    !plugins_allowed()
}

/// The plugins in the folder [`icebreak_plugins_store::FOLDER_VARIABLE`] names: none when it names
/// none, or in safe mode.
pub fn load_from_environment() -> Vec<icebreak_plugins_ui::Found> {
    icebreak_plugins_ui::load_from_environment(safe_mode())
}

/// Whether a session that starts has a plugin system to open: plugins are
/// kept under `data_dir`, on or off, or [`icebreak_plugins_store::FOLDER_VARIABLE`]
/// names some. Without any, nothing is opened until Settings asks.
pub fn any_kept(data_dir: &std::path::Path) -> bool {
    std::env::var_os(icebreak_plugins_store::FOLDER_VARIABLE).is_some()
        || icebreak_plugins_store::store::Store::open(data_dir)
            .is_ok_and(|store| store.root().exists())
}

/// Safe mode's watch over the run (`safe_mode`): a panic is written into
/// the record with the plugin it happened in, and on Linux a signal that
/// ends Icebreak (a logout, a shutdown, Ctrl+C) while nothing hangs ends the
/// record cleanly, so a computer turned off with Icebreak open doesn't ask
/// about plugins at the next start. Called once, before the window opens.
pub fn watch_the_run() {
    icebreak_plugins_store::safe_mode::watch_panics();
    #[cfg(target_os = "linux")]
    signals::install();
}

/// The run ends on purpose: its safe-mode record goes, so the next start
/// finds nothing to ask about.
pub fn run_ended() {
    icebreak_plugins_store::safe_mode::end_all();
}

#[cfg(target_os = "linux")]
mod signals {
    /// Deletes the record unless the window hangs on a plugin, then lets the
    /// signal do what it did before: `SA_RESETHAND` put the default back, so
    /// raising it again ends the process as it would have.
    extern "C" fn ended(signal: libc::c_int) {
        // Two atomic loads and two `unlink`s: all safe in a signal handler.
        if !icebreak_plugins_store::safe_mode::hung_now()
            && let Some((record, lock)) = icebreak_plugins_store::safe_mode::ending_files()
        {
            // SAFETY: both are NUL-terminated paths that live for the
            // program's life (a `OnceLock`), and `unlink` is
            // async-signal-safe.
            unsafe {
                libc::unlink(record.as_ptr());
                libc::unlink(lock.as_ptr());
            }
        }
        // SAFETY: `raise` is async-signal-safe.
        unsafe {
            libc::raise(signal);
        }
    }

    /// Takes the three signals a desktop or a terminal ends a program with,
    /// each only while nobody else has: a handler someone installed keeps
    /// its signal.
    pub fn install() {
        for signal in [libc::SIGTERM, libc::SIGHUP, libc::SIGINT] {
            // SAFETY: `sigaction` with zeroed structs and an empty mask is
            // the documented way to read and set a disposition; the handler
            // only does async-signal-safe work.
            unsafe {
                let mut before: libc::sigaction = std::mem::zeroed();
                if libc::sigaction(signal, std::ptr::null(), &mut before) != 0
                    || before.sa_sigaction != libc::SIG_DFL
                {
                    continue;
                }
                let mut action: libc::sigaction = std::mem::zeroed();
                action.sa_sigaction = ended as extern "C" fn(libc::c_int) as usize;
                action.sa_flags = libc::SA_RESETHAND;
                libc::sigemptyset(&mut action.sa_mask);
                libc::sigaction(signal, &action, std::ptr::null_mut());
            }
        }
    }
}
