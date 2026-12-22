//! The frame Settings, Server Settings and Channel Settings share, so they
//! read as one design: a card over the dimmed window, its sidebar of pages
//! under their groups' headings, the open page's name and Close over a
//! line, and the page in one column.

use crate::icons;
use rune::{El, Icon, ScrollSpec, col, el, row, text};

use crate::{
    look::{Look, type_},
    widgets::line,
    window::Window,
};

/// The sidebar's width.
pub const SIDEBAR: f32 = 253.0;
/// The widest a page's content is.
pub const COLUMN: f32 = 696.0;
/// The card's margin from the window's edges.
const MARGIN: f32 = 40.0;
/// From the line under the page's head to the first title's row.
const TOP: f32 = 64.0;

/// The sidebar's ground and padding, down which its parts stack.
pub fn sidebar(w: &Window) -> El {
    col()
        .w(w.side(SIDEBAR))
        .h_full()
        .min_h(0.0)
        .px(16.)
        .pt(20.)
        .pb(12.)
        .gap(10.0)
        .fill(w.look.rail)
}

/// A group of pages' heading.
pub fn nav_heading(look: &Look, words: &str) -> El {
    text(words.to_owned())
        .font(type_::MENU)
        .color(look.muted)
        .w_full()
        .px(10.0)
        .py(4.0)
        .truncate()
}

/// The line between two groups.
pub fn nav_divider(look: &Look) -> El {
    el().w_full().h(1.).my(8.).fill(look.line)
}

/// A page's row in the sidebar, its icon before its name where it has one.
/// The caller says what a press does.
pub fn nav_row(
    w: &Window,
    key: String,
    label: &str,
    icon: Option<&'static Icon>,
    active: bool,
    danger: bool,
) -> El {
    let look = &w.look;
    let ink = if danger {
        look.danger
    } else if active {
        look.text
    } else {
        look.secondary
    };
    let mut nav = row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .w_full()
        .h(w.tap(36.0))
        .px(10.0)
        .gap(10.)
        .items_center()
        .radius(8.0)
        .fill(if active { look.active } else { look.rail })
        .hover(look.hover);
    if let Some(icon) = icon {
        nav = nav.child(icons::draw(icon, 18., ink));
    }
    nav.child(
        text(label.to_owned())
            .font(if active { type_::NAME } else { type_::ROW })
            .color(ink)
            .truncate(),
    )
}

/// The page's name with Close at its end, over a line.
pub fn head(
    w: &Window,
    title: &str,
    close_key: &str,
    close_label: &str,
    close: fn(&mut Window),
) -> El {
    let look = &w.look;
    col()
        .w_full()
        .child(
            row()
                .w_full()
                .h(50.0)
                .pl(20.0)
                .pr(7.)
                .items_center()
                .child(
                    text(title.to_owned())
                        .font(type_::HEAD)
                        .color(look.text)
                        .grow(1.0)
                        .truncate(),
                )
                .child(icons::ghost_button(
                    look,
                    close_key,
                    &icons::X,
                    close_label,
                    (36., 20.),
                    look.secondary,
                    Some(close),
                )),
        )
        .child(line(look))
}

/// The open page's part of the card, scrolling under its head: `content`
/// in one column, centred.
pub fn page(w: &Window, key: &str, content: El) -> El {
    col()
        .key(key.to_owned())
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_margin(w.field_margin())
        .items_center()
        .child(
            col()
                .w_full()
                .max_w(COLUMN + 32.0)
                .px(16.)
                .pt(if w.compact() { 16. } else { TOP })
                .pb(24.)
                .gap(32.0)
                .child(content),
        )
}

/// The right side of the card: `head` over `page`.
pub fn right(look: &Look) -> El {
    col()
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .min_h(0.0)
        .fill(look.chat)
}

/// The card: `nav` and `right`, a line between, filling the window less its
/// margin.
pub fn card(w: &Window, key: &str, nav: El, right: El) -> El {
    let look = &w.look;
    let layout = w.mobile.layout();
    row()
        .key(key.to_owned())
        .w((layout.width - 2.0 * MARGIN).max(0.0))
        .h((layout.height - 2.0 * MARGIN).max(0.0))
        .border(1.0, look.line)
        .radius(12.0)
        .fill(look.chat)
        .child(nav)
        .child(el().w(1.).h_full().fill(look.line))
        .child(right)
}

/// `card` over the dimmed window, under the title bar's band.
pub fn backdrop(w: &Window, key: &str, card: El) -> El {
    col()
        .key(key.to_owned())
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .fill(w.look.rail.alpha(0.75))
        .pb(w.areas.titlebar.height.get())
        .center()
        .child(card)
}
