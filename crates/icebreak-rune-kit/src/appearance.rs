//! What the desktop asks of the window's look: light or dark, and less
//! motion. Rune reads both (Linux: the XDG desktop portal, with GSettings,
//! GTK and `kdeglobals` where it has none; Windows and macOS: the system's
//! own; iOS and Android: the platform's) and runs the view again when
//! either changes, so the window follows a live change with no watcher of
//! its own. The view holds `&Window`, so it notes what it was given here and
//! the rest of the window reads the note.

use std::cell::Cell;

use icebreak_themes::themes::Mode;
use rune::{Cx, WindowBackdrop};

pub struct System {
    dark: Cell<bool>,
    reduced_motion: Cell<bool>,
    /// The desktop blurs behind the window (Windows asks for its Acrylic).
    blur: Cell<bool>,
}

impl Default for System {
    /// Dark, as the window drew before it asked, until the first frame.
    fn default() -> Self {
        Self {
            dark: Cell::new(true),
            reduced_motion: Cell::new(false),
            blur: Cell::new(true),
        }
    }
}

impl System {
    /// Takes what the desktop asks, as the view is run.
    pub fn observe<State>(&self, cx: &Cx<State>) {
        self.dark.set(cx.system_dark());
        self.reduced_motion.set(cx.system_reduced_motion());
        self.blur
            .set(cx.window_backdrop_supported(if cfg!(windows) {
                WindowBackdrop::Acrylic
            } else {
                WindowBackdrop::Blur
            }));
    }

    /// Whether the desktop can blur what's behind the window.
    pub fn blur_supported(&self) -> bool {
        self.blur.get()
    }

    /// Whether the desktop asks for less motion.
    pub fn reduced_motion(&self) -> bool {
        self.reduced_motion.get()
    }

    /// The mode the desktop asks for, which a theme that follows it takes.
    #[allow(dead_code, reason = "the themes area's Auto reads it")]
    pub fn mode(&self) -> Mode {
        if self.dark.get() {
            Mode::Dark
        } else {
            Mode::Light
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_is_dark_and_moves_until_the_desktop_says_otherwise() {
        let system = System::default();
        assert_eq!(system.mode(), Mode::Dark);
        assert!(!system.reduced_motion());
    }
}
