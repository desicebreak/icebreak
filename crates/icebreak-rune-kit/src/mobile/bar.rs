//! The compact conversation's top bar: Back, the room's name, and a button
//! that opens its actions in a sheet.

use icebreak_text::i18n::tr;
use rune::{El, col, row};

use crate::window::Window;

/// The smallest side of something a finger presses.
pub const TAP: f32 = 44.0;

/// The conversation header's actions (Threads, Pins, Members and the rest):
/// side by side on the desktop, and in the compact layout one under the
/// other, for the sheet to hold.
pub fn tools(w: &Window) -> El {
    if w.compact() {
        col().w_full()
    } else {
        row().gap(8.0).items_center()
    }
}

/// The round button of the bar: the icon in a `TAP`-sized target.
fn button(w: &Window, key: &str, label: &str, glyph: &'static rune::Icon) -> El {
    let look = &w.look;
    row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .size(TAP, TAP)
        .center()
        .radius(TAP / 2.0)
        .hover(look.hover)
        .child(crate::icons::draw(glyph, 24.0, look.secondary))
}

/// Back, as Escape is: the page above this one.
pub fn back(w: &Window, key: &str) -> El {
    button(w, key, tr("Back"), &crate::icons::CHEVRON_LEFT).on_press(|w: &mut Window| {
        w.escape();
    })
}

/// The compact header: Back, the name, the `calls` it may start, and More,
/// which opens `tools` in a sheet. They are the desktop header's own actions.
pub fn header(w: &Window, title: El, calls: Vec<El>, tools: El) -> El {
    *w.mobile.tools.borrow_mut() = Some(tools);
    row()
        .key("conversation/header")
        .w_full()
        .h(TAP + 8.0)
        .px(4.0)
        .gap(4.0)
        .items_center()
        .child(back(w, "mobile/back"))
        .child(title.grow(1.0))
        .children(calls)
        .child(
            button(w, "mobile/more", tr("More"), &crate::icons::ELLIPSIS)
                .on_press(|w: &mut Window| w.mobile.more_open = !w.mobile.more_open),
        )
}

/// The bar over a panel's page: Back, its `title`, and a line under it.
pub fn panel_bar(w: &Window, title: &str) -> El {
    col()
        .key("mobile/panel-bar")
        .w_full()
        .child(
            row()
                .w_full()
                .h(TAP + 8.0)
                .px(4.0)
                .items_center()
                .gap(4.0)
                .child(back(w, "mobile/back"))
                .child(
                    rune::text(title.to_owned())
                        .font(crate::look::type_::TITLE)
                        .color(w.look.text)
                        .truncate(),
                ),
        )
        .child(crate::widgets::line(&w.look))
}
