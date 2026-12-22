//! The thin line Discord's desktop draws under the title bar and around the
//! channel list: the columns right of it carry their own piece of the top.

use rune::El;

use crate::window::Window;

/// `column` with the frame's line along its top, on the desktop layout.
pub(super) fn top(w: &Window, column: El) -> El {
    if w.compact() {
        column
    } else {
        column.border_sides([1.0, 0.0, 0.0, 0.0], w.look.line)
    }
}
