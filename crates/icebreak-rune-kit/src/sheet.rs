//! The frame Settings, Server Settings and Channel Settings share, so they
//! read as one design: a card over the dimmed window, its sidebar of pages
//! under their groups' headings, the open page's name and Close over a
//! line, and the page in one column.

use crate::icons;
use rune::{El, Icon, ScrollSpec, col, el, row, text};

use crate::{
    look::{Look, type_},
    mobile::{self, TAP},
    motion,
    widgets::line,
    window::Window,
};

/// The sidebar's width.
pub const SIDEBAR: f32 = 253.0;
/// The widest a column of a page's content is.
pub const COLUMN: f32 = 696.0;
/// The narrowest a column is where a page is spread over several, how many it
/// takes at most, and the room between two.
const NARROWEST: f32 = 520.0;
const COLUMNS: usize = 2;
const BETWEEN: f32 = 56.0;
/// The room a page keeps at each side.
const SIDE: f32 = 24.0;
/// The card's margin from the window's edges.
const MARGIN: f32 = 40.0;
/// From the line under the page's head to the first title's row.
const TOP: f32 = 32.0;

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
    // A phone shows the list on its own, with no page of it open.
    let active = active && !w.compact();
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

/// The page's name with Close at its end, over a line. On a phone, where the
/// page is on its own, Back to the list of pages comes before it instead.
pub fn head(
    w: &Window,
    title: &str,
    close_key: &str,
    close_label: &str,
    close: fn(&mut Window),
) -> El {
    let look = &w.look;
    let bar = if w.compact() {
        row()
            .h(TAP + 8.0)
            .px(4.0)
            .gap(4.0)
            .child(mobile::back(w, "mobile/back"))
    } else {
        row().h(50.0).pl(20.0).pr(7.)
    };
    col()
        .w_full()
        .child(
            bar.w_full()
                .items_center()
                .child(
                    text(title.to_owned())
                        .font(type_::HEAD)
                        .color(look.text)
                        .grow(1.0)
                        .truncate(),
                )
                .children((!w.compact()).then(|| {
                    icons::ghost_button(
                        look,
                        close_key,
                        &icons::X,
                        close_label,
                        (36., 20.),
                        look.secondary,
                        Some(close),
                    )
                })),
        )
        .child(line(look))
}

/// The most of the window's width the card takes: past what a sidebar and a
/// page's columns fill, it would only be empty.
const WIDEST: f32 =
    SIDEBAR + COLUMNS as f32 * COLUMN + (COLUMNS - 1) as f32 * BETWEEN + 2.0 * SIDE + 1.0;

fn card_width(w: &Window) -> f32 {
    (w.mobile.layout().width - 2.0 * MARGIN).clamp(0.0, WIDEST)
}

fn wide_width(w: &Window) -> f32 {
    (w.mobile.layout().width - 2.0 * MARGIN).max(0.0)
}

/// The width a [`wide_page`]'s content has.
pub fn wide_room(w: &Window) -> f32 {
    if w.compact() {
        return (w.mobile.layout().width - 32.0).max(0.0);
    }
    (wide_width(w) - SIDEBAR - 1.0 - 2.0 * SIDE).max(0.0)
}

/// How many columns `parts` parts of a page take on a card with `room` points
/// for them: as many as fit, and no more than there are parts to fill.
fn columns(room: f32, parts: usize) -> usize {
    let fit = ((room + BETWEEN) / (NARROWEST + BETWEEN)) as usize;
    fit.clamp(1, COLUMNS).min(parts.max(1))
}

/// How tall a part is next to the others, near enough to share them out: its
/// lines of words, and a picture or a control as much again.
fn weight(part: &El) -> usize {
    1 + part.children.iter().map(weight).sum::<usize>()
}

/// Where each of `count` columns ends, so that `weights` keep their order,
/// down one column and on at the top of the next, and the tallest is as short
/// as can be.
fn ends(weights: &[usize], count: usize) -> Vec<usize> {
    let fits = |most: usize| {
        let (mut ends, mut sum) = (vec![], 0);
        for (at, weight) in weights.iter().enumerate() {
            if sum > 0 && sum + weight > most {
                ends.push(at);
                sum = 0;
            }
            sum += weight;
        }
        ends.push(weights.len());
        ends
    };
    let mut least = weights.iter().copied().max().unwrap_or(0);
    let mut most = weights.iter().sum::<usize>().max(least);
    while least < most {
        let middle = (least + most) / 2;
        if fits(middle).len() <= count {
            most = middle;
        } else {
            least = middle + 1;
        }
    }
    fits(least)
}

/// The key of what stays across a page's columns.
const OVER: &str = "sheet/over";

/// What a page has over its columns when it's spread, as its tabs or a
/// search field: its first child.
pub fn over() -> El {
    col().key(OVER).w_full().gap(16.0)
}

/// [`page`], its `content`'s parts spread over as many columns as a wide
/// window has room for, in order, in place of one down its middle.
pub fn spread(w: &Window, key: &str, mut content: El) -> El {
    if w.compact() {
        return page(w, key, content);
    }
    let room = card_width(w) - SIDEBAR - 1.0 - 2.0 * SIDE;
    let top = content
        .children
        .first()
        .is_some_and(|first| first.key.as_deref() == Some(OVER))
        .then(|| content.children.remove(0));
    // A line of words stays with what it's about, under it.
    let mut parts: Vec<Vec<El>> = vec![];
    let mut lead = vec![];
    for part in std::mem::take(&mut content.children) {
        let leads = part.children.is_empty();
        lead.push(part);
        if !leads {
            parts.push(std::mem::take(&mut lead));
        }
    }
    match parts.last_mut() {
        Some(last) => last.append(&mut lead),
        None => parts.push(lead),
    }
    let count = columns(room, parts.len());
    if count == 1 {
        content.children = top.into_iter().chain(parts.into_iter().flatten()).collect();
        return page(w, key, content);
    }
    let weights: Vec<usize> = parts
        .iter()
        .map(|part| part.iter().map(weight).sum())
        .collect();
    let ends = ends(&weights, count);
    let width = ((room - (count - 1) as f32 * BETWEEN) / count as f32).min(COLUMN);
    let mut parts = parts.into_iter();
    let mut at = 0;
    let mut across = row().gap(BETWEEN).items_start();
    for end in ends {
        across = across.child(
            col()
                .w(width)
                .min_w(0.0)
                .gap(16.0)
                .children(parts.by_ref().take(end - at).flatten()),
        );
        at = end;
    }
    let wide = count as f32 * width + (count - 1) as f32 * BETWEEN;
    let content = match top {
        Some(top) => col().w_full().gap(32.0).child(top).child(across),
        None => across,
    };
    framed(w, key, content, wide + 2.0 * SIDE)
}

/// [`page`] with room for `beside` next to its column, as a picture of what's
/// set there.
pub fn page_beside(w: &Window, key: &str, content: El, beside: f32) -> El {
    framed(w, key, content, COLUMN + BETWEEN + beside + 2.0 * SIDE)
}

/// [`wide_page`] in a [`short_card`]: as tall as `content`, scrolling only once
/// the card has no more room.
pub fn short_page(w: &Window, key: &str, content: El) -> El {
    if w.compact() {
        return page(w, key, content);
    }
    scrolled(w, key, content, wide_width(w)).shrink()
}

/// [`page`] as wide as a [`wide_card`] gives it: `content` lays itself out
/// over [`wide_room`].
pub fn wide_page(w: &Window, key: &str, content: El) -> El {
    if w.compact() {
        return page(w, key, content);
    }
    framed(w, key, content, wide_width(w))
}

/// The open page's part of the card, scrolling under its head: `content`
/// in one column, centred.
pub fn page(w: &Window, key: &str, content: El) -> El {
    framed(w, key, content, COLUMN + 32.0)
}

/// `page`, showing the section called `name`: another section's content rises
/// into place where the last one's was.
pub fn section(mut page: El, name: &str) -> El {
    let shown = std::mem::take(&mut page.children).into_iter();
    page.children = shown
        .map(|part| motion::section(part.key(format!("sheet/section/{name}"))))
        .collect();
    page
}

/// `content` scrolling under the page's head, centred, `widest` at most.
fn framed(w: &Window, key: &str, content: El, widest: f32) -> El {
    scrolled(w, key, content, widest).grow(1.0)
}

fn scrolled(w: &Window, key: &str, content: El, widest: f32) -> El {
    col()
        .key(key.to_owned())
        .w_full()
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_margin(w.field_margin())
        .items_center()
        .child(
            col()
                .w_full()
                .max_w(widest)
                .px(if w.compact() || widest <= COLUMN + 32.0 {
                    16.
                } else {
                    SIDE
                })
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
    card_of(w, key, nav, right, card_width(w))
}

/// [`card`] over the whole window less its margin, for pages that lay
/// themselves out over an ultrawide's width ([`wide_page`]).
pub fn wide_card(w: &Window, key: &str, nav: El, right: El) -> El {
    card_of(w, key, nav, right, wide_width(w))
}

/// [`wide_card`] no taller than its page or its sidebar needs, for a page with
/// little on it. Its top and its sidebar are where the full card has them, so
/// that the sidebar's rows stay under the pointer from page to page.
pub fn short_card(w: &Window, key: &str, nav: El, right: El) -> El {
    let most = card_height(w);
    col().h(most).child(
        framed_card(w, key, nav, right, wide_width(w))
            .max_h(most)
            .min_h(0.0),
    )
}

fn card_height(w: &Window) -> f32 {
    (w.mobile.layout().height - 2.0 * MARGIN).max(0.0)
}

fn card_of(w: &Window, key: &str, nav: El, right: El, width: f32) -> El {
    framed_card(w, key, nav, right, width).h(card_height(w))
}

fn framed_card(w: &Window, key: &str, nav: El, right: El, width: f32) -> El {
    let look = &w.look;
    row()
        .key(key.to_owned())
        .w(width)
        .border(1.0, look.line)
        .radius(12.0)
        .clip_rounded(12.0)
        .fill(look.chat)
        .child(nav)
        .child(el().w(1.).h_full().fill(look.line))
        .child(right)
}

/// `card` over the dimmed window, under the title bar's band. It takes the
/// pointer, which would otherwise reach what it covers.
pub fn backdrop(w: &Window, key: &str, card: El) -> El {
    let card = if w.compact() {
        motion::page(card)
    } else {
        motion::dialog(card)
    };
    motion::layer(
        col()
            .key(key.to_owned())
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .fill(w.look.rail.alpha(0.75))
            .pb(w.areas.titlebar.height.get())
            .center()
            .on_press(|_: &mut Window| {})
            .child(card),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_takes_the_columns_its_room_and_parts_allow() {
        // A laptop's window, a portrait monitor's, a wide one's and an
        // ultrawide's.
        assert_eq!(columns(700.0, 5), 1);
        assert_eq!(columns(1200.0, 5), 2);
        assert_eq!(columns(1448.0, 5), 2);
        assert_eq!(columns(1448.0, 1), 1, "none is left empty");
        assert_eq!(columns(5000.0, 9), COLUMNS);
        assert_eq!(columns(300.0, 0), 1);
    }

    #[test]
    fn columns_keep_the_parts_in_order_and_even() {
        assert_eq!(ends(&[4, 4, 4, 4], 2), [2, 4]);
        assert_eq!(ends(&[9, 1, 1, 1], 2), [1, 4]);
        assert_eq!(ends(&[1, 1, 9], 2), [2, 3]);
        assert_eq!(ends(&[3], 3), [1]);
    }
}
