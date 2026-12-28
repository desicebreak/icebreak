//! The compact layout's bottom sheet: a scrim that closes it and a card
//! holding the content, no taller than the window, which scrolls past that.

use rune::{El, ScrollSpec, col, el};

use crate::{look::rgb, motion, window::Window};

/// The card's corners: its foot meets the window's edge.
const TOP: [f32; 4] = [12.0, 12.0, 0.0, 0.0];

/// `content` in a sheet from the bottom, keyed `key`; the scrim over the
/// rest of the window runs `close`. It belongs among the window's overlays,
/// which the system's bars aren't kept from, so its foot clears them.
pub fn bottom(w: &Window, key: &str, content: El, close: fn(&mut Window)) -> El {
    let look = &w.look;
    motion::layer(
        col()
            .key(key.to_owned())
            .w_full()
            .h_full()
            .absolute(0.0, 0.0)
            .justify_end()
            // Dimmed behind the card too, which rises over it.
            .fill(rgb(0x000000).alpha(0.55))
            .child(
                el().key(format!("{key}/scrim"))
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .on_press(close),
            )
            .child(motion::sheet(
                col()
                    .w_full()
                    .fill(look.sidebar)
                    .corners(TOP)
                    .clip_corners(TOP)
                    .pb(w.mobile.layout().inset[2])
                    .child(
                        col()
                            .key(format!("{key}/card"))
                            .w_full()
                            .max_h(w.card_height(f32::MAX))
                            .min_h(0.0)
                            .scroll(ScrollSpec {
                                stick_bottom: false,
                            })
                            .child(content),
                    ),
            )),
    )
}

/// The conversation's actions, in a sheet from the bottom.
pub fn more(w: &Window, tools: El) -> El {
    let content = col().w_full().padding(8.0).child(tools);
    bottom(w, "mobile/sheet", content, |w| w.mobile.more_open = false)
}
