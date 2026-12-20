//! Whose title bar the window has, as the window opens: Icebreak's own, drawn
//! by the view (`view/title_bar.rs`) over a window Rune made without the
//! desktop's frame, or the desktop's. Appearance's "Use the system title
//! bar" is read once at start, as the window is made with or without a
//! frame; Discord's bar under it or in it follows its switch at once.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::prefs::Prefs;

/// Whether this is a headless test of the window (this crate's own, or
/// `icebreak-rune`'s, which turn on the `testing` feature): the window is laid
/// out without a title bar wherever they run.
const TESTING: bool = cfg!(any(test, feature = "testing"));

/// Discord's bar: the Back and Forward arrows, the place, the Inbox and Help.
pub const HEIGHT: f32 = 32.0;
/// Icebreak's own bar without Discord's parts: only the window's buttons.
pub const SLIM: f32 = 22.0;

/// Desktops whose windows have title bars, as `XDG_CURRENT_DESKTOP` names
/// them. Others, tiling compositors among them, draw none, or draw a bar
/// the app can't know of, so Icebreak draws its own there.
const FRAMED: [&str; 14] = [
    "KDE",
    "GNOME",
    "Unity",
    "Cinnamon",
    "X-Cinnamon",
    "XFCE",
    "MATE",
    "LXQt",
    "LXDE",
    "Budgie",
    "Pantheon",
    "Deepin",
    "COSMIC",
    "Enlightenment",
];

/// Whether any of the desktops in a colon-separated `XDG_CURRENT_DESKTOP`,
/// such as "ubuntu:GNOME", gives its windows title bars.
fn framed(desktops: &str) -> bool {
    desktops.split(':').any(|desktop| {
        FRAMED
            .iter()
            .any(|framed| desktop.eq_ignore_ascii_case(framed))
    })
}

/// Where Icebreak can draw its own title bar: on Linux and Windows. macOS
/// keeps its native bar.
pub const fn offered() -> bool {
    cfg!(any(target_os = "linux", windows))
}

/// Whether the desktop draws the title bar unless the person chose: on
/// Windows Discord's look draws its own, and on a Linux desktop not known to
/// give windows one, it's none at all. The tests lay the window out without
/// a bar wherever they run.
fn system_by_default() -> bool {
    if TESTING || cfg!(windows) {
        return TESTING;
    }
    std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|desktops| framed(&desktops))
}

/// Appearance's "Use the system title bar", the desktop's way until chosen.
pub fn system(prefs: &Prefs) -> bool {
    prefs
        .get::<bool>("system_title_bar")
        .unwrap_or_else(system_by_default)
}

/// Whether Discord's bar shows, in Icebreak's own frame or under the desktop's.
/// The tests lay the window out without it until one asks.
pub fn discord(prefs: &Prefs) -> bool {
    prefs.flag("discord_bar", !TESTING)
}

/// Whether the window opens without the desktop's frame, for Icebreak's own.
pub fn own(prefs: &Prefs) -> bool {
    offered() && !system(prefs)
}

/// What the window opened with, for the view to draw by.
static STARTED_OWN: AtomicBool = AtomicBool::new(false);

/// Remembers what `run` made the window with.
pub fn started(own: bool) {
    STARTED_OWN.store(own, Ordering::Relaxed);
}

/// Whether the window was made without the desktop's frame.
pub fn started_own() -> bool {
    STARTED_OWN.load(Ordering::Relaxed)
}

/// The room the bar takes at the window's top, given whether Discord's
/// parts are in it, and whether Icebreak's own frame is the window's.
pub fn height(own: bool, discord: bool) -> f32 {
    if discord {
        HEIGHT
    } else if own {
        SLIM
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn framed_desktops_by_name() {
        assert!(framed("KDE"));
        assert!(framed("ubuntu:GNOME"));
        assert!(framed("X-Cinnamon"));
        assert!(!framed("Hyprland"));
        assert!(!framed("sway"));
        assert!(!framed("niri"));
        assert!(!framed(""));
    }

    #[test]
    fn the_bar_takes_what_its_parts_need() {
        assert_eq!(height(true, true), HEIGHT);
        assert_eq!(height(false, true), HEIGHT);
        assert_eq!(height(true, false), SLIM);
        assert_eq!(height(false, false), 0.0);
    }
}
