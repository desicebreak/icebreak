//! The rows a picker's sections make, and which of them to have pictures
//! ready for: those on screen, then those a scroll is about to bring.

use std::{
    ops::Range,
    sync::atomic::{AtomicU64, Ordering},
};

use icebreak_rune_kit::{ui::picker::PickerAsked, window::Window};

use super::WindowPicker;

/// How many screens of rows are asked for past those on screen, below them
/// and above.
const BELOW: usize = 3;
const ABOVE: usize = 2;
/// The rows taken to be on screen until the list says.
const FIRST: usize = 8;

/// The rows of a list of sections: a head each, then its tiles, `columns` to
/// a row.
pub(super) struct Rows {
    starts: Vec<usize>,
    pub count: usize,
    pub columns: usize,
}

impl Rows {
    /// Of sections with this many tiles each, none in one folded away.
    pub fn new(columns: usize, sections: impl Iterator<Item = usize>) -> Self {
        let mut count = 0;
        let starts = sections
            .map(|tiles| {
                let start = count;
                count += 1 + tiles.div_ceil(columns);
                start
            })
            .collect();
        Self {
            starts,
            count,
            columns,
        }
    }

    /// The row of the `nth` section's head.
    pub fn start(&self, nth: usize) -> usize {
        self.starts[nth]
    }

    /// The section `row` is in, and the first of its tiles there; none for
    /// its head.
    pub fn at(&self, row: usize) -> (usize, Option<usize>) {
        let nth = self
            .starts
            .partition_point(|&start| start <= row)
            .saturating_sub(1);
        let below = row.saturating_sub(self.starts.get(nth).copied().unwrap_or(0));
        (nth, below.checked_sub(1).map(|line| line * self.columns))
    }

    /// The rows of tiles between `from` and `to`, down the list, where a row
    /// is `height` tall: each with its section, its first tile and its top.
    pub fn between(
        &self,
        from: f32,
        to: f32,
        height: f32,
    ) -> impl Iterator<Item = (usize, usize, f32)> {
        let ends = self.starts.iter().skip(1).copied();
        let ends = ends.chain(std::iter::once(self.count));
        let sections = self.starts.iter().zip(ends).enumerate();
        sections.flat_map(move |(nth, (&start, end))| {
            let lines = end - start - 1;
            let top = (start - nth) as f32 * height + (nth + 1) as f32 * super::grid::HEADING;
            let line = |y: f32| ((y - top).max(0.0) / height) as usize;
            let first = line(from).min(lines);
            (first..lines.min(line(to) + 1))
                .map(move |line| (nth, line * self.columns, top + line as f32 * height))
                .filter(move |&(_, _, y)| y < to && y + height > from)
        })
    }

    /// The sections and first tiles of the rows to have pictures for, those
    /// on screen first.
    pub fn near(&self, shown: &Range<usize>) -> impl Iterator<Item = (usize, usize)> {
        around(shown, self.count).filter_map(|row| match self.at(row) {
            (nth, Some(first)) => Some((nth, first)),
            (_, None) => None,
        })
    }
}

/// Of `count` rows, those `shown`, then the ones below, then those above, the
/// nearest first.
pub(super) fn around(shown: &Range<usize>, count: usize) -> impl Iterator<Item = usize> + use<> {
    let shown = if shown.is_empty() {
        0..FIRST
    } else {
        shown.clone()
    };
    let screen = shown.len();
    let end = shown.end.min(count);
    let start = shown.start.min(end);
    let below = end..(end + screen * BELOW).min(count);
    let above = start.saturating_sub(screen * ABOVE)..start;
    (start..end).chain(below).chain(above.rev())
}

/// The list shows the rows `shown`: the rail marks the first one's section,
/// and the pictures around them are asked for. Says whether the mark moved,
/// which is all there's to build again: what plays is `playing`'s to say.
pub(super) fn seen(w: &mut Window, rows: &Rows, shown: Range<usize>) -> bool {
    let section = (!shown.is_empty()).then(|| rows.at(shown.start).0);
    let before = std::mem::replace(&mut w.picker.row_section, section);
    scrolled(w, shown);
    before != section
}

/// The list shows the rows `shown`; as [`seen`], for one without sections.
pub(super) fn scrolled(w: &mut Window, shown: Range<usize>) {
    if w.picker.rows != shown {
        w.picker.rows = shown;
        w.sync_picker();
    }
}

/// Whether the pictures near the rows on screen are yet to be asked for, with
/// the list `plan` in `columns`, and now they are.
pub(super) fn to_ask(w: &mut Window, plan: u64, columns: usize) -> bool {
    let now = PickerAsked {
        plan,
        columns,
        rows: w.picker.rows.clone(),
        folded: w.picker.folded.len(),
    };
    if w.picker.asked.as_ref() == Some(&now) {
        return false;
    }
    w.picker.asked = Some(now);
    true
}

/// A number no list made before has, to tell a new one by.
pub(super) fn stamp() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// The addresses in `urls` once each, in their order, with none empty.
pub(super) fn once<'a>(urls: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    urls.filter(|url| !url.is_empty() && seen.insert(*url))
        .map(str::to_owned)
        .collect()
}

/// How many of its `tiles` the section `title` shows: none while folded away.
pub(super) fn unfolded(w: &Window, title: &str, tiles: usize) -> usize {
    if super::grid::folded(w, title) {
        0
    } else {
        tiles
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_knows_its_section_and_first_tile() {
        // Heads at 0, 4 and 5: ten tiles in fours, a folded section, two.
        let rows = Rows::new(4, [10, 0, 2].into_iter());
        assert_eq!(rows.count, 7);
        assert_eq!((rows.start(1), rows.start(2)), (4, 5));
        assert_eq!(rows.at(0), (0, None));
        assert_eq!(rows.at(3), (0, Some(8)));
        assert_eq!(rows.at(4), (1, None));
        assert_eq!(rows.at(6), (2, Some(0)));
        // A head is 32 px: the last row's from 32 * 3 + 48 * 3.
        let between: Vec<_> = rows.between(100.0, 241.0, 48.0).collect();
        assert_eq!(between, [(0, 4, 80.0), (0, 8, 128.0), (2, 0, 240.0)]);
        let near: Vec<_> = rows.near(&(5..7)).collect();
        assert_eq!(near, [(2, 0), (0, 8), (0, 4), (0, 0)]);
    }

    #[test]
    fn what_a_scroll_brings_next_comes_after_whats_on_screen() {
        let near: Vec<_> = around(&(10..12), 100).collect();
        assert_eq!(near, [10, 11, 12, 13, 14, 15, 16, 17, 9, 8, 7, 6]);
        // Before the list says, and once a search made it shorter.
        assert_eq!(around(&(0..0), 3).collect::<Vec<_>>(), [0, 1, 2]);
        assert_eq!(around(&(40..42), 3).collect::<Vec<_>>(), [2, 1, 0]);
    }
}
