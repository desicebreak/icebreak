//! Long messages fold, when Settings' Collapse long messages is on: one
//! more than fifteen lines tall is cut to twelve, with Show more under it
//! (and Show less once it's whole). The height isn't known until the body
//! is laid out, so the first frame measures it (`on_layout`) and notes the
//! tall ones; the next cuts them. Shown whole stays in `Window::revealed`,
//! under `<item>/more`, and goes with the room.

use icebreak_core::i18n::tr;
use rune::{El, col, text};

use icebreak_rune_kit::{look::type_, window::Window};

/// What a line of a message body takes, near enough to count them by.
const LINE: f32 = 21.0;
/// A body this tall folds, to `CUT`.
const TALL: f32 = 15.0 * LINE;
const CUT: f32 = 12.0 * LINE;

/// `content`, the body of message `item`, folded if it's long.
pub fn body(w: &Window, item: &str, content: El) -> El {
    if !w.prefs.flag("collapse_long", false) {
        return content;
    }
    if !w.areas.messages.long.contains(item) {
        let noted = item.to_owned();
        return col()
            .w_full()
            .on_layout(move |w: &mut Window, [_, _, _, height]| {
                if height > TALL {
                    w.areas.messages.long.insert(noted.clone());
                }
            })
            .child(content);
    }
    let key = format!("{item}/more");
    let whole = w.revealed.contains(&key);
    let look = &w.look;
    let toggle = text(if whole {
        tr("Show less")
    } else {
        tr("Show more")
    })
    .key(format!("fold/{item}"))
    .role("button")
    .focusable(true)
    .font(type_::SMALL)
    .color(look.accent)
    .on_press(move |w: &mut Window| {
        if !w.revealed.remove(&key) {
            w.revealed.insert(key.clone());
        }
    });
    let shown = if whole {
        content
    } else {
        col().w_full().max_h(CUT).clip_rounded(0.0).child(content)
    };
    col().w_full().gap(2.0).child(shown).child(toggle)
}
