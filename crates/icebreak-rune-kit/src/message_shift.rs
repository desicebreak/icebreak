//! Shift held over a message: its toolbar shows everything its menu offers
//! (docs/client/timeline.md). The modifier keys, the keys typed and the
//! window's focus feed it; it takes none of them.

use icebreak_app_state::{Action, OverlayAction, SavedAction};

use crate::window::Window;

/// Whether the toolbar of the message under the pointer shows it all. Not
/// while writing: a capital would flash it open under a pointer left there.
pub fn shown(w: &Window) -> bool {
    let ui = &w.areas.messages;
    ui.shift && !ui.typed
}

/// Shift is `held`, or let go of, as when the window loses the focus. True
/// when that changes what the view shows.
pub fn held(w: &mut Window, held: bool) -> bool {
    if w.areas.messages.shift == held {
        return false;
    }
    w.areas.messages.shift = held;
    if w.areas.messages.hovered.is_none() || w.areas.messages.typed {
        return false;
    }
    ask(w);
    true
}

/// Asks for what the actions follow, as the menu does when it opens: the
/// room's app commands and the bookmarks, each unless it's known.
pub fn ask(w: &mut Window) {
    if shown(w) {
        w.dispatch(Action::Overlay(OverlayAction::AskAppCommands));
        w.dispatch(Action::Saved(SavedAction::Load));
    }
}
