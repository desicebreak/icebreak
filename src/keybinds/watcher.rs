//! The watcher: picks what hears keys on this desktop, and what to say where
//! none does.

use std::{any::Any, collections::HashMap, sync::Arc};

use icebreak_protocol::{
    keybinds::{Reach, Status, Watched},
    runtime::BackgroundRuntime,
};

use super::{Sink, Toggled, focused, matcher::Matcher};

/// Tells where keybinds work, whenever that changes; from any thread.
pub(super) type Report = Arc<dyn Fn(Status) + Send + Sync>;

/// A status of keybinds working only in Icebreak's window, for `why`.
pub(super) fn focused_only(why: &'static str) -> Status {
    Status {
        reach: Reach::Focused(why),
        given: HashMap::new(),
    }
}

/// Keybinds heard in every app: they work in every app.
pub(super) fn everywhere() -> Status {
    Status {
        reach: Reach::Everywhere,
        given: HashMap::new(),
    }
}

/// Watches keybinds in every app it can, until dropped.
pub struct Watcher {
    /// What hears keys in other apps; it stops when dropped.
    global: Option<Box<dyn Any>>,
}

impl Watcher {
    /// Starts watching `watched`. `toggled` hears toggling keybinds and
    /// `told` where they work whenever that changes, both from any thread.
    /// The window's own key events stand in where nothing else hears keys
    /// (`window_key`).
    pub fn start(
        watched: Vec<Watched>,
        runtime: &BackgroundRuntime,
        toggled: Toggled,
        told: impl Fn(Status) + Send + Sync + 'static,
    ) -> Self {
        let sink = Sink::new(toggled);
        focused::install(Matcher::new(&watched), sink.clone());
        let report: Report = Arc::new(move |now: Status| {
            focused::stand_in(matches!(now.reach, Reach::Focused(_)));
            told(now);
        });
        tracing::info!(
            keybinds = watched.len(),
            keys = watched
                .iter()
                .map(|watched| format!("{:?} {}", watched.action, watched.keys.name()))
                .collect::<Vec<_>>()
                .join(", "),
            "watching keybinds"
        );
        Self {
            global: start_global(&watched, runtime, report, sink),
        }
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        // What hears keys stops first, so nothing holds a key after this.
        drop(self.global.take());
        focused::remove();
        icebreak_audio::push_to_talk::hold(false);
        icebreak_audio::push_to_talk::hold_mute(false);
    }
}

#[cfg(target_os = "linux")]
fn start_global(
    watched: &[Watched],
    runtime: &BackgroundRuntime,
    report: Report,
    sink: Sink,
) -> Option<Box<dyn Any>> {
    // Wayland's desktops grab keys through the portal; X11 lets any client
    // hear every key.
    if std::env::var_os("WAYLAND_DISPLAY").is_some_and(|value| !value.is_empty()) {
        super::portal::start(watched, runtime, report, sink)
    } else {
        super::x11::start(Matcher::new(watched), report, sink)
    }
}

#[cfg(any(windows, target_os = "macos"))]
fn start_global(
    watched: &[Watched],
    _runtime: &BackgroundRuntime,
    report: Report,
    sink: Sink,
) -> Option<Box<dyn Any>> {
    super::hooks::start(Matcher::new(watched), report, sink)
}

#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
fn start_global(
    _watched: &[Watched],
    _runtime: &BackgroundRuntime,
    report: Report,
    _sink: Sink,
) -> Option<Box<dyn Any>> {
    report(focused_only(icebreak_text::i18n::tr(
        "Icebreak can't watch keys in other apps on this system yet",
    )));
    None
}
