//! What the system says about its memory. A platform with nothing to wait on
//! here says it through the window (`App::on_memory_warning`): Android's
//! `onTrimMemory`, iOS's memory warning and macOS's pressure source.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub(crate) use linux::own_free_percent;

use std::time::Duration;

use crate::Source;

/// For tests and measurements, which nobody makes a shared machine short of
/// memory for: with this set, what the system says goes unheard, so that only
/// the test warns. Its value is the seconds after which to act as though the
/// system had, or anything else to never do so.
const TEST: &str = "ICEBREAK_TEST_MEMORY_SHORT";

pub(crate) fn start() {
    let Some(test) = std::env::var_os(TEST) else {
        #[cfg(target_os = "linux")]
        linux::start();
        #[cfg(windows)]
        windows::start();
        return;
    };
    if let Some(after) = test.to_str().and_then(|after| after.parse().ok()) {
        spawn("icebreak-memory-test", move || {
            std::thread::sleep(Duration::from_secs(after));
            crate::warn(Source::Test);
        });
    }
}

/// Whether a warning from `source` counts.
pub(crate) fn heard(source: Source) -> bool {
    source == Source::Test || std::env::var_os(TEST).is_none()
}

fn spawn(name: &str, run: impl FnOnce() + Send + 'static) {
    if let Err(error) = std::thread::Builder::new().name(name.to_owned()).spawn(run) {
        tracing::warn!(%error, "memory goes unwatched");
    }
}
