//! Parts of a settings page side by side, as many as its width takes.

use icebreak_rune_kit::{
    look::{Look, type_},
    sheet,
    window::Window,
};
use rune::{El, TextEdit, col, row, text_input};

/// The narrowest a column is, the widest, and the room between two.
const NARROWEST: f32 = 420.0;
const WIDEST: f32 = 860.0;
const BETWEEN: f32 = 48.0;

/// How many of `parts` go side by side in `room`.
fn fits(room: f32, parts: usize) -> usize {
    (((room + BETWEEN) / (NARROWEST + BETWEEN)) as usize).clamp(1, parts.max(1))
}

/// How tall a part is next to the others, near enough to share them out.
fn weight(part: &El) -> usize {
    1 + part.children.iter().map(weight).sum::<usize>()
}

/// How many parts each of `count` columns takes, in order and one at least, so
/// that the tallest is as short as can be.
fn shares(weights: &[usize], count: usize) -> Vec<usize> {
    if count <= 1 {
        return vec![weights.len()];
    }
    let tallest = |shares: &[usize]| {
        let mut at = 0;
        let sums = shares.iter().map(|share| {
            at += share;
            weights[at - share..at].iter().sum::<usize>()
        });
        sums.max().unwrap_or(0)
    };
    (1..=weights.len() - (count - 1))
        .map(|first| {
            let mut all = vec![first];
            all.extend(shares(&weights[first..], count - 1));
            all
        })
        .min_by_key(|all| tallest(all))
        .unwrap_or_default()
}

/// Whether the page has room for two columns.
pub fn beside(w: &Window) -> bool {
    !w.compact() && fits(sheet::wide_room(w), 2) == 2
}

/// `parts` side by side across the page; those without room for a column
/// of their own share one with the part before.
pub fn across(w: &Window, parts: Vec<El>) -> El {
    within(w, sheet::wide_room(w), parts)
}

/// [`across`] in `room` of the page.
pub fn within(w: &Window, room: f32, parts: Vec<El>) -> El {
    let count = if w.compact() {
        1
    } else {
        fits(room, parts.len())
    };
    if count == 1 {
        return col().w_full().gap(28.0).children(parts);
    }
    let width = ((room - (count - 1) as f32 * BETWEEN) / count as f32).min(WIDEST);
    let weights: Vec<usize> = parts.iter().map(weight).collect();
    let mut parts = parts.into_iter();
    let mut across = row().w_full().gap(BETWEEN).items_start();
    for take in shares(&weights, count) {
        across = across.child(
            col()
                .w(width)
                .min_w(0.0)
                .gap(28.0)
                .children(parts.by_ref().take(take)),
        );
    }
    across
}

/// A list on the left and what's open of it in the rest of the page.
pub fn list_and_open(w: &Window, list: El, open: impl FnOnce(f32) -> El) -> El {
    let room = (sheet::wide_room(w) - NARROWEST - BETWEEN).max(0.0);
    row()
        .w_full()
        .gap(BETWEEN)
        .items_start()
        .child(col().w(NARROWEST).min_w(0.0).child(list))
        .child(col().w(room).min_w(0.0).child(open(room)))
}

/// A text field of several lines, at least `height` tall.
pub fn area(
    look: &Look,
    edit: &TextEdit,
    key: &str,
    label: &str,
    placeholder: &str,
    height: f32,
    find: fn(&mut Window) -> &mut TextEdit,
) -> El {
    text_input(edit, type_::BODY)
        .key(key)
        .label(label)
        .placeholder(placeholder, look.faint)
        .color(look.text)
        .w_full()
        .min_h(height)
        .padding(12.0)
        .radius(6.0)
        .fill(look.field)
        .on_edit(find)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_takes_as_many_columns_as_it_has_room_and_parts_for() {
        assert_eq!(fits(380.0, 3), 1);
        assert_eq!(fits(898.0, 3), 2);
        assert_eq!(fits(3058.0, 3), 3);
        assert_eq!(fits(3058.0, 1), 1);
    }

    #[test]
    fn columns_share_the_parts_evenly_in_order() {
        assert_eq!(shares(&[4, 4, 4], 3), [1, 1, 1]);
        assert_eq!(shares(&[3, 3, 6], 2), [2, 1]);
        assert_eq!(shares(&[9, 2, 2, 2], 2), [1, 3]);
        assert_eq!(shares(&[5, 5, 5, 5, 1], 2), [2, 3]);
        assert_eq!(shares(&[5, 1], 1), [2]);
    }
}
