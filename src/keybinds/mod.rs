//! Keybinds, as Discord's: keys held together that do something in any app,
//! such as push to talk or toggling mute. One [`Watcher`] watches them all,
//! through the crate that fits each desktop (`docs/keybinds.md`):
//!
//! | Desktop | How | Heard |
//! | --- | --- | --- |
//! | Wayland | the GlobalShortcuts portal, by `ashpd` ([`portal`]) | what the desktop matched, press and release |
//! | X11 | XInput 2's raw events, by `x11rb` ([`x11`]) | every key and Mouse 4 and 5, whatever has the focus |
//! | Windows, macOS | keyboard and mouse hooks, by `handy-keys` ([`hooks`]) | the keys that crate names, and Mouse 4 and 5 |
//!
//! Where none of these works they work while Icebreak's window has the
//! focus ([`focused`]), and settings say so.
//!
//! Every source hands key events, or the portal's matched shortcuts, to one
//! [`Matcher`], which says when each keybind goes down and up. Holding
//! keybinds (push to talk, push to mute) set [`icebreak_audio::push_to_talk`]'s
//! atomics from the thread that hears the key, so the microphone never waits
//! on the window; the others go to the window's event loop through
//! [`Toggled`].

mod focused;
#[cfg(any(windows, target_os = "macos"))]
mod hooks;
#[cfg(any(windows, target_os = "macos", all(test, target_os = "linux")))]
mod keys;
mod matcher;
#[cfg(target_os = "linux")]
mod portal;
#[cfg(windows)]
mod raw_input;
mod watcher;
#[cfg(target_os = "linux")]
mod x11;

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

pub use focused::window_key;
pub use icebreak_protocol::keybinds::*;
pub use watcher::Watcher;

/// Hears toggling keybinds, from any thread; see [`Action`].
pub type Toggled = Arc<dyn Fn(Action) + Send + Sync>;

/// Does what a keybind says as its keys go down or come up.
#[derive(Clone)]
pub(crate) struct Sink {
    toggled: Toggled,
}

impl Sink {
    pub(crate) fn new(toggled: Toggled) -> Self {
        Self { toggled }
    }

    pub(crate) fn act(&self, action: Action, down: bool) {
        match action {
            Action::Unassigned => {}
            Action::PushToTalk => icebreak_audio::push_to_talk::hold(down),
            Action::PushToMute => icebreak_audio::push_to_talk::hold_mute(down),
            toggles if down => (self.toggled)(toggles),
            _ => {}
        }
    }
}

/// While settings record a keybind, keybinds do nothing new.
static PAUSED: AtomicBool = AtomicBool::new(false);

/// Keybinds stop and start doing things, as recording starts and stops.
/// Keybinds held already keep on until their keys come up.
pub fn pause(paused: bool) {
    PAUSED.store(paused, Ordering::Relaxed);
}

pub(crate) fn paused() -> bool {
    PAUSED.load(Ordering::Relaxed)
}
