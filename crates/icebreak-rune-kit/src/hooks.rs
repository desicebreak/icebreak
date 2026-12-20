//! What the kit's code asks of the window's own crate: the few things it
//! calls that only the whole window can do. `icebreak-rune` installs them
//! once, in `app_spec`, before any window is made.

use std::sync::OnceLock;

use crate::window::Window;

/// What the whole window does for the kit.
pub struct Hooks {
    /// Escape: closes the topmost layer, true when one closed
    /// (`window/keys.rs`).
    pub escape: fn(&mut Window) -> bool,
}

static HOOKS: OnceLock<Hooks> = OnceLock::new();

/// Sets the hooks; a second call (another window in the same process, as the
/// tests make) keeps the first.
pub fn install(hooks: Hooks) {
    let _ = HOOKS.set(hooks);
}

impl Window {
    /// Escape, as the window's keys take it.
    pub fn escape(&mut self) -> bool {
        HOOKS.get().is_some_and(|hooks| (hooks.escape)(self))
    }
}
