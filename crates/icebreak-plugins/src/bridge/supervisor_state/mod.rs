use super::*;

mod bridge;

pub use bridge::*;

impl Drop for Supervisor {
    /// Forgets the helper's process id: the task is what holds the process, so
    /// once this is dropped the process is ending, whether it was asked to or
    /// the task was aborted because nothing is enabled any more. The page would
    /// otherwise show a helper that isn't there.
    fn drop(&mut self) {
        self.shared.set_helper_pid(None);
    }
}

/// How much memory a process holds of its own, in bytes: its private
/// anonymous pages, resident (`RssAnon`) or swapped out (`VmSwap`).
///
/// That is the figure `docs/measurements` reports for the helper. `VmRSS` also
/// counts the pages of the helper's own program and libraries that are mapped
/// in, 9 to 15 MiB, which the system can drop and read again at any time.
///
/// Linux and Android report it in `/proc/<pid>/status`; elsewhere this doesn't read it,
/// and the page says the helper is running without a number.
pub(super) fn process_memory(pid: u32) -> Option<u64> {
    if !cfg!(any(target_os = "linux", target_os = "android")) {
        return None;
    }
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    own_memory(&status)
}

/// [`process_memory`] from a `/proc/<pid>/status`: `RssAnon` plus `VmSwap`,
/// with a kernel that has no swap line counting none.
fn own_memory(status: &str) -> Option<u64> {
    let kilobytes = |key: &str| {
        status
            .lines()
            .find_map(|line| line.strip_prefix(key))
            .and_then(|rest| rest.split_whitespace().next()?.parse::<u64>().ok())
    };
    let anonymous = kilobytes("RssAnon:")?;
    let swapped = kilobytes("VmSwap:").unwrap_or(0);
    Some((anonymous + swapped) * 1024)
}

/// Milliseconds since the Unix epoch, which is what a topic event carries.
pub(super) fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

/// A fault's sentence, as a line in the plugin's own log: the row that says
/// "Suspended: kept crashing" has the why under it, and the detail's log keeps
/// it after the status has moved on.
pub(super) fn failure(reason: &str) -> LogRecord {
    LogRecord {
        level: LogLevel::Error,
        target: "icebreak".to_owned(),
        message: reason.to_owned(),
        at: now_ms(),
    }
}

/// Notes a failure in the plugin's log, through the registry's ring.
pub(super) fn note_failure(shared: &Shared, plugin: &PluginId, reason: &str) {
    shared.registry_mut().note_log(plugin, failure(reason));
}

/// A running supervisor task and the channel into it.
pub struct Supervisor {
    pub(super) commands: tokio::sync::mpsc::UnboundedSender<Request>,
    /// The half both threads read, to say the process is gone when this is.
    pub(super) shared: Arc<Shared>,
    /// Aborted when this value goes, which also drops the session and with it
    /// the helper's process. The application's runtime, which runs it, outlives
    /// the bridge.
    pub(super) task: Task,
}
