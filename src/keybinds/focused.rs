//! Keybinds from the window's own key events, while nothing else hears
//! them. The window hands its keys on from the thread its event filter runs
//! on, so the matcher here is behind a lock and isn't the window's.

use std::sync::{
    Mutex, MutexGuard,
    atomic::{AtomicBool, Ordering},
};

use super::{Sink, matcher::Matcher};

static FOCUSED: Mutex<Option<(Matcher, Sink)>> = Mutex::new(None);

/// The window's own key events stand in for global keys.
static ON: AtomicBool = AtomicBool::new(false);

fn lock() -> MutexGuard<'static, Option<(Matcher, Sink)>> {
    FOCUSED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Keeps the keybinds to run by the window's keys.
pub(super) fn install(matcher: Matcher, sink: Sink) {
    *lock() = Some((matcher, sink));
}

/// Whether the window's keys run keybinds, which is so where no global keys
/// work.
pub(super) fn stand_in(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

/// Stops running keybinds by the window's keys, and lets what they held go.
pub(super) fn remove() {
    stand_in(false);
    let taken = lock().take();
    if let Some((mut matcher, sink)) = taken {
        matcher.release_all(&mut |action, down| sink.act(action, down));
    }
}

/// The window's own key going down or up, by its scan code, or the focus
/// going (none), as the window hands them on: runs keybinds while no
/// global keys work.
pub fn window_key(scancode: Option<u32>, pressed: bool) {
    if !ON.load(Ordering::Relaxed) {
        return;
    }
    let mut focused = lock();
    let Some((matcher, sink)) = focused.as_mut() else {
        return;
    };
    let out = &mut |action, down| sink.act(action, down);
    match scancode {
        Some(code) => matcher.key(code, pressed, out),
        None => matcher.release_all(out),
    }
}
