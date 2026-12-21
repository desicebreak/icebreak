//! What encodes a share, kept in the window between shares: the first
//! share's worker asks each GPU and reports what it found, and later shares
//! on the same window GPU start from that. Asking takes up to seconds
//! where a GPU has more than one driver. A share that ends in an error
//! forgets it, so the next one asks again.

use std::sync::Mutex;

use super::{Engines, GpuTarget};

/// The engines found, and the window GPU they were found for.
static FOUND: Mutex<Option<(Option<GpuTarget>, Engines)>> = Mutex::new(None);

fn found() -> std::sync::MutexGuard<'static, Option<(Option<GpuTarget>, Engines)>> {
    FOUND
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The engines found for a share from `gpu`, if a share found them.
pub(super) fn cached(gpu: Option<&GpuTarget>) -> Option<Engines> {
    found()
        .as_ref()
        .filter(|(found_for, _)| found_for.as_ref() == gpu)
        .map(|(_, engines)| engines.clone())
}

/// Keeps what a share from `gpu` found.
pub(super) fn remember(gpu: Option<GpuTarget>, engines: Engines) {
    *found() = Some((gpu, engines));
}

/// Lets go of what was found.
pub(super) fn forget() {
    *found() = None;
}
