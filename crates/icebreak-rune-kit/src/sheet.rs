//! The close button of a full-window sheet (a server's or a channel's
//! settings): round, with "ESC" under it, and "Close …" for its tip.

use crate::icons;
use icebreak_text::i18n::{self, tr};
use rune::{El, col, row, text};

use crate::{look::type_, window::Window};

/// The round close button with ESC under it; `name` is what it closes.
pub fn close(w: &Window, key: &str, name: &str, press: fn(&mut Window)) -> El {
    let look = &w.look;
    let tip = i18n::fill(tr("Close {}"), &[&name]);
    col()
        .items_center()
        .gap(2.0)
        .child(
            row()
                .key(key)
                .role("button")
                .label(tip.as_str())
                .help(tip.as_str())
                .focusable(true)
                .size(36.0, 36.0)
                .center()
                .radius(18.0)
                .fill(look.raised)
                .hover(look.hover)
                .child(rune::icon(&icons::X, 18.0).color(look.secondary))
                .on_press(press),
        )
        .child(text(tr("ESC")).font(type_::SMALL).color(look.muted))
}
