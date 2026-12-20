//! Headless tests for the servers area's second half: the server dialogs,
//! channel settings, forums, sign-in, discovery and threads.

mod dialogs;
mod discover;
// The Matrix build asks for a Matrix ID first, with no token field.
#[cfg(not(feature = "matrix"))]
mod signin;
mod threads;

use rune::{Key, KeyEvent, Mods, Runtime};

use crate::window::Window;

/// Settles the window after the state was changed directly.
fn settle(runtime: &mut Runtime<Window>) {
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
}

fn escape(runtime: &mut Runtime<Window>) {
    runtime.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    runtime.frame(1.0 / 60.0);
}
