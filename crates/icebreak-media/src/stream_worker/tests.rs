use super::*;
use super::{
    process::{how, running_icebreak},
    serve::serve,
    sink::Sink,
    types::wayland_session,
};
use icebreak_model::voice::Resolution;

#[cfg(target_os = "linux")]
mod gpu_share;
mod lifecycle;
mod transport;
// The CPU share's preview, which Linux, sharing on a GPU only, hasn't.
#[cfg(not(target_os = "linux"))]
mod preview;
mod share;

/// Ends the whole test binary when a test outlasts `limit`, naming it. A
/// test that hangs inside a driver can hold a lock every other test then
/// waits on, so failing that test alone would leave the run hanging.
/// Dropping it as the test ends, passed or not, hangs up on the watch.
#[cfg(target_os = "linux")]
pub(super) struct TimeLimit {
    _done: std::sync::mpsc::Sender<()>,
}

#[cfg(target_os = "linux")]
impl TimeLimit {
    pub(super) fn new(test: &'static str, limit: Duration) -> Self {
        let (done, finished) = std::sync::mpsc::channel::<()>();
        std::thread::spawn(move || {
            if let Err(std::sync::mpsc::RecvTimeoutError::Timeout) = finished.recv_timeout(limit) {
                // Past the test's captured output, which would go unread.
                let _ = writeln!(
                    std::io::stderr(),
                    "{test} took longer than {limit:?}: ending the tests"
                );
                // SAFETY: `_exit` ends the process at once. Unlike `exit` it
                // runs no exit handlers, which would wait on the lock a hung
                // driver holds.
                unsafe { libc::_exit(101) };
            }
        });
        Self { _done: done }
    }
}
