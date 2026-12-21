//! Keybinds on Windows and macOS: `handy-keys`' keyboard and mouse hooks (a
//! low-level hook on Windows, an event tap on macOS), which see every key
//! going down and up and Mouse 4 and 5, and leave every event to the app it's
//! for. A thread takes what they hear to the matcher.
//!
//! macOS asks the person to allow Icebreak in System Settings, Privacy &
//! Security, Accessibility; until they do the keybinds work in Icebreak's
//! window, and settings say so.

use std::{
    any::Any,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use handy_keys::{Error, KeyboardListener};
use icebreak_text::i18n::tr;

use super::{
    Sink, keys,
    matcher::Matcher,
    watcher::{Report, everywhere, focused_only},
};

/// How long the thread waits for a key before it looks whether it's to stop.
const IDLE: Duration = Duration::from_secs(1);

/// The thread that takes what the hooks hear; stops when dropped.
struct Hooks {
    stop: Arc<AtomicBool>,
}

impl Drop for Hooks {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Hears keys in every app, or says that it can't.
pub(super) fn start(mut matcher: Matcher, report: Report, sink: Sink) -> Option<Box<dyn Any>> {
    #[cfg(windows)]
    super::raw_input::drop_it();
    let listener = match KeyboardListener::new() {
        Ok(listener) => listener,
        Err(error) => {
            tracing::info!(%error, "no global keybinds from the hooks");
            report(focused_only(match error {
                Error::AccessibilityNotGranted => tr(
                    "macOS hasn't allowed Icebreak to watch keys in other apps; allow it in System Settings, under Privacy & Security, Accessibility",
                ),
                _ => tr("Icebreak couldn't watch keys in other apps"),
            }));
            return None;
        }
    };
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    let lost = report.clone();
    let spawned = std::thread::Builder::new()
        .name("icebreak-keybinds".into())
        .spawn(move || {
            let out = &mut |action, down| sink.act(action, down);
            while !stopped.load(Ordering::Relaxed) {
                match listener.recv_timeout(IDLE) {
                    Ok(event) => {
                        if !stopped.load(Ordering::Relaxed) {
                            keys::heard(&mut matcher, &event, out);
                        }
                    }
                    Err(Error::Timeout) => {}
                    Err(error) => {
                        tracing::warn!(%error, "lost the keybind hooks");
                        matcher.release_all(out);
                        lost(focused_only(tr("Icebreak lost the keys of other apps")));
                        return;
                    }
                }
            }
        });
    if let Err(error) = spawned {
        tracing::warn!(%error, "no thread for the keybind hooks");
        report(focused_only(tr(
            "Icebreak couldn't watch keys in other apps",
        )));
        return None;
    }
    report(everywhere());
    Some(Box::new(Hooks { stop }))
}
