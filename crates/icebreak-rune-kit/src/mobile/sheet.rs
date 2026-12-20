//! A bottom sheet over the compact page: a scrim that closes it and a card
//! holding the content.

use rune::{El, col, el};

use crate::{look::rgb, window::Window};

/// The conversation's actions, in a sheet from the bottom.
pub fn more(w: &Window, tools: El) -> El {
    let look = &w.look;
    col()
        .key("mobile/sheet")
        .w_full()
        .h_full()
        .absolute(0.0, 0.0)
        .justify_end()
        .child(
            el().key("mobile/sheet/scrim")
                .w_full()
                .grow(1.0)
                .fill(rgb(0x000000).alpha(0.55))
                .on_press(|w: &mut Window| w.mobile.more_open = false),
        )
        .child(
            col()
                .key("mobile/sheet/card")
                .w_full()
                .padding(16.0)
                .pb(24.0 + w.mobile.layout().inset[2])
                .fill(look.sidebar)
                .child(tools),
        )
}
