//! The Unicode emoji Discord names differently from GitHub's shortcodes, by
//! Discord's name, sorted. Written by `scripts/discord-emoji-names` from
//! emojibase-data 15.3.0 (MIT); see there. The rows sit in `names/`, in parts
//! that keep each file short, and are joined here.

mod first_0;
mod first_1;
mod names_0;
mod names_1;
mod names_2;

type Rows = &'static [(&'static str, &'static str)];

/// The rows of every part, in order, as one array.
const fn join<const LEN: usize>(parts: &[Rows]) -> [(&'static str, &'static str); LEN] {
    let mut joined = [("", ""); LEN];
    let (mut at, mut part) = (0, 0);
    while part < parts.len() {
        let rows = parts[part];
        let mut row = 0;
        while row < rows.len() {
            joined[at] = rows[row];
            at += 1;
            row += 1;
        }
        part += 1;
    }
    assert!(at == LEN);
    joined
}

pub const NAMES: Rows =
    &join::<{ names_0::ROWS.len() + names_1::ROWS.len() + names_2::ROWS.len() }>(&[
        names_0::ROWS,
        names_1::ROWS,
        names_2::ROWS,
    ]);

/// Each emoji's first name, by the emoji, sorted, where it isn't GitHub's
/// first shortcode: the one Discord's settings keep a favourite by.
pub const FIRST: Rows =
    &join::<{ first_0::ROWS.len() + first_1::ROWS.len() }>(&[first_0::ROWS, first_1::ROWS]);
