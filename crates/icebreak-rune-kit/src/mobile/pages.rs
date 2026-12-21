//! A settings screen as the compact layout draws it: a list page of its
//! sections, then the open section's page, each across the window under a
//! Back bar. Settings, Server Settings and Channel Settings share it.

use rune::{El, col, row};

use super::bar;
use crate::window::Window;

/// `nav` (the sections) or `right` (the open section) as a whole page.
/// `detail` is whether a section has been chosen; `Window::mobile_detail_back`
/// returns from it, as Back does.
pub fn sections(w: &Window, key: &str, nav: El, right: El, detail: bool) -> El {
    let [top, right_inset, bottom, left] = w.mobile.layout().inset;
    let look = &w.look;
    col()
        .key(key.to_owned())
        .w_full()
        .h_full()
        .pt(top)
        .pr(right_inset)
        .pb(bottom)
        .pl(left)
        .fill(if detail { look.chat } else { look.rail })
        .child(bar::panel_bar(w))
        .child(
            row()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(if detail { right } else { nav }),
        )
}
