//! Zero-alloc ASCII fast-path helpers for case-insensitive place matching,
//! falling back to Unicode lowercasing only when either string has non-ASCII
//! bytes.

use super::{name_score, person_score};

#[inline]
fn fold_byte(byte: u8, dash_as_space: bool) -> u8 {
    let lowered = byte.to_ascii_lowercase();
    if dash_as_space && lowered == b'-' {
        b' '
    } else {
        lowered
    }
}

fn eq_folded(name: &str, query: &str, dash_as_space: bool) -> bool {
    name.len() == query.len()
        && name
            .bytes()
            .zip(query.bytes())
            .all(|(nb, qb)| fold_byte(nb, dash_as_space) == qb)
}

fn starts_with_folded(name: &str, query: &str, dash_as_space: bool) -> bool {
    name.len() >= query.len()
        && name
            .bytes()
            .zip(query.bytes())
            .all(|(nb, qb)| fold_byte(nb, dash_as_space) == qb)
}

fn in_order_folded(name: &str, query: &str, dash_as_space: bool) -> bool {
    let mut letters = name.bytes().map(|byte| fold_byte(byte, dash_as_space));
    query
        .bytes()
        .filter(|byte| !byte.is_ascii_whitespace())
        .all(|wanted| letters.any(|letter| letter == wanted))
}

/// Whether `haystack` (in any case, optionally folding `-` to space) contains
/// `needle` (already lowercased).
pub(super) fn contains_folded(haystack: &str, needle: &str, dash_as_space: bool) -> bool {
    if needle.is_empty() {
        return true;
    }
    if haystack.is_ascii() && needle.is_ascii() {
        let h = haystack.as_bytes();
        let n = needle.as_bytes();
        if n.len() > h.len() {
            return false;
        }
        return h.windows(n.len()).any(|window| {
            window
                .iter()
                .zip(n)
                .all(|(&hb, &nb)| fold_byte(hb, dash_as_space) == nb)
        });
    }
    let lowered = haystack.to_lowercase();
    if dash_as_space {
        lowered.replace('-', " ").contains(needle)
    } else {
        lowered.contains(needle)
    }
}

/// [`name_score`] without allocating `name.to_lowercase()` for ASCII strings.
pub(super) fn name_score_folded(name: &str, query: &str) -> u32 {
    if name.is_ascii() && query.is_ascii() {
        if eq_folded(name, query, true) {
            10
        } else if starts_with_folded(name, query, true) {
            7
        } else if contains_folded(name, query, true) {
            5
        } else if query
            .split([',', ' '])
            .filter(|word| !word.is_empty())
            .all(|word| contains_folded(name, word, true))
        {
            3
        } else if in_order_folded(name, query, true) {
            1
        } else {
            0
        }
    } else {
        name_score(&name.to_lowercase(), query)
    }
}

/// [`person_score`] without allocating `name.to_lowercase()` for ASCII strings.
pub(super) fn person_score_folded(name: &str, query: &str) -> u32 {
    if name.is_ascii() && query.is_ascii() {
        if starts_with_folded(name, query, false) {
            10
        } else if in_order_folded(name, query, false) {
            1
        } else {
            0
        }
    } else {
        person_score(&name.to_lowercase(), query)
    }
}
