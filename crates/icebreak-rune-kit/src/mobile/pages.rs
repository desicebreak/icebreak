//! A settings screen as the compact layout draws it: a list page of its
//! sections under a Back bar, then the open section's page, whose head has
//! Back, each across the window. Settings, Server Settings and Channel Settings share it.

use rune::{El, ScrollSpec, Tx, col, row};

use super::bar;
use crate::window::Window;

/// `nav` (the sections) or `right` (the open section) as a whole page.
/// `detail` is whether a section has been chosen; `Window::mobile_detail_back`
/// returns from it, as Back does.
pub fn sections(w: &Window, key: &str, title: &str, nav: El, right: El, detail: bool) -> El {
    let [top, right_inset, bottom, left] = w.mobile.layout().inset;
    let look = &w.look;
    let screen = col()
        .key(key.to_owned())
        .w_full()
        .h_full()
        .pt(top)
        .pr(right_inset)
        .pb(bottom)
        .pl(left)
        .fill(if detail { look.chat } else { look.rail });
    let page = |page: El| row().w_full().grow(1.0).min_h(0.0).child(page);
    if detail {
        screen.child(page(right))
    } else {
        screen.child(bar::panel_bar(w, title)).child(page(nav))
    }
}

/// `list`, the sections, scrolling under `key`: Back from a section's page
/// finds it where it was left.
pub fn section_list(key: &'static str, list: El) -> El {
    section_list_short(key, list).grow(1.0)
}

/// [`section_list`] as tall as its rows, for a card no taller than it needs.
pub fn section_list_short(key: &'static str, list: El) -> El {
    col()
        .key(key)
        .w_full()
        .shrink()
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .on_scroll_offset_state(move |w: &mut Window, at, tx: &mut Tx| {
            tx.live_only();
            if std::mem::take(&mut w.mobile.sections_back) {
                tx.scroll_to_y(key, w.mobile.sections_at);
            } else {
                w.mobile.sections_at = at.offset[1];
            }
        })
        .child(list)
}
