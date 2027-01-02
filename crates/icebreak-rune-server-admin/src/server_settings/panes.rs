//! Panes side by side over a wide page, each scrolling what it holds, as
//! Audit Log and Bans lay a list, its chosen row's details and what sums it
//! up; and the facts the details are made of.

use icebreak_rune_kit::{
    icons,
    look::{Look, type_},
    sheet,
    window::Window,
};
use icebreak_text::i18n::{self, tr};
use rune::{El, ScrollSpec, Transition, col, row, text};

/// From this much room on, a list has its details beside it.
pub const BESIDE: f32 = 860.0;
/// The room between two panes.
pub const GAP: f32 = 20.0;
/// What a page's height loses to the settings' frame: the card's margins,
/// its head and the page's own padding.
const FRAME: f32 = 190.0;
const LOWEST: f32 = 320.0;

/// Whether the page has room for a list and its details.
pub fn beside(w: &Window) -> bool {
    !w.compact() && sheet::wide_room(w) >= BESIDE
}

/// How tall panes are that end with the page, `over` points under its top.
pub fn height(w: &Window, over: f32) -> f32 {
    (w.mobile.layout().height - FRAME - over).max(LOWEST)
}

/// A pane `high` tall, scrolling `content`, from its top again once it's about
/// another `subject`. The caller gives its width.
pub fn pane(look: &Look, key: &str, subject: &str, high: f32, content: El) -> El {
    col()
        .key(key.to_owned())
        .h(high)
        .min_w(0.0)
        .radius(10.0)
        .border(1.0, look.line)
        .clip_rounded(10.0)
        .child(
            col()
                .key(format!("{key}/{subject}"))
                // What it showed goes at once: two texts over each other
                // can't be read.
                .transition(Transition::none())
                .w_full()
                .h_full()
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(content),
        )
}

/// A title inside a pane.
pub fn heading(look: &Look, words: &str) -> El {
    text(words.to_owned())
        .font(type_::HEAD)
        .color(look.text)
        .w_full()
        .wrap()
}

/// Something the details tell, under what it is.
pub fn fact(look: &Look, label: &str, value: impl Into<String>) -> El {
    col()
        .w(220.0)
        .max_w_full()
        .gap(2.0)
        .child(
            text(label.to_owned())
                .font(type_::SMALL)
                .color(look.secondary),
        )
        .child(
            text(value.into())
                .font(type_::ROW)
                .color(look.text)
                .w_full()
                .wrap(),
        )
}

/// An id, under whose it is, with Copy beside it.
pub fn id(look: &Look, key: &str, label: &str, value: &str) -> El {
    let copied = value.to_owned();
    row()
        .w(220.0)
        .max_w_full()
        .gap(6.0)
        .items_center()
        .child(
            col()
                .min_w(0.0)
                .gap(2.0)
                .child(
                    text(label.to_owned())
                        .font(type_::SMALL)
                        .color(look.secondary),
                )
                .child(
                    text(value.to_owned())
                        .font(type_::SMALL)
                        .color(look.text)
                        .truncate()
                        .selectable(true),
                ),
        )
        .child(
            icons::ghost_button(
                look,
                key,
                &icons::COPY,
                &i18n::fill(tr("Copy {}"), &[&label]),
                (28.0, 15.0),
                look.secondary,
                None::<fn(&mut Window)>,
            )
            .focusable(true)
            .hover(look.hover)
            .on_press(move |_: &mut Window, tx: &mut rune::Tx| tx.copy(&copied)),
        )
}

/// What a moderator wrote, set apart.
pub fn reason(look: &Look, words: &str, given: bool) -> El {
    text(words.to_owned())
        .font(type_::ROW)
        .color(if given { look.text } else { look.secondary })
        .w_full()
        .wrap()
        .selectable(given)
        .padding(12.0)
        .radius(8.0)
        .fill(look.raised)
}
