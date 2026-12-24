//! Which submenu shows as the pointer moves over a menu: a row that has one
//! opens it, and any other row closes the one open. The way from a row to its
//! submenu can cross the rows under it, so the one open stays for a moment
//! after the pointer leaves its row, and for good once the pointer is on it.

use rune::{Tx, WakeKey};

/// How long the one open stays, in seconds: enough to cross a row or two on
/// the way to it.
pub const GRACE: f64 = 0.15;

const WAKE: WakeKey = WakeKey::new(0x7375_626d_656e);

/// The submenu the pointer asked for in place of the one open, and since when
/// it may have it. `None` asks for no submenu.
#[derive(Clone, Copy, Debug)]
pub struct Pending<T>(Option<(f64, Option<T>)>);

impl<T> Default for Pending<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T: Copy + PartialEq> Pending<T> {
    /// The pointer is on a row whose submenu is `row`, or that has none.
    /// Nothing open, it opens at once.
    pub fn point(&mut self, open: &mut Option<T>, row: Option<T>, tx: &mut Tx) {
        self.point_at(open, row, tx.clock());
        if let Some((due, _)) = self.0 {
            tx.wake_at_key(WAKE, due);
        }
    }

    fn point_at(&mut self, open: &mut Option<T>, row: Option<T>, now: f64) {
        if open.is_none() || *open == row {
            self.0 = None;
            *open = row;
        } else {
            self.0 = Some((now + GRACE, row));
        }
    }

    /// The pointer reached the open submenu: it stays.
    pub fn keep(&mut self) {
        self.0 = None;
    }

    /// Each frame: gives way to what the pointer asked for once its time is
    /// up. True when that changed what shows.
    pub fn settle(&mut self, open: &mut Option<T>, tx: &mut Tx) -> bool {
        self.settle_at(open, tx.clock())
    }

    fn settle_at(&mut self, open: &mut Option<T>, now: f64) -> bool {
        let Some((_, row)) = self.0.filter(|(due, _)| *due <= now) else {
            return false;
        };
        self.0 = None;
        std::mem::replace(open, row) != row
    }
}

#[cfg(test)]
mod tests {
    use super::{GRACE, Pending};

    #[test]
    fn another_row_closes_the_submenu_after_a_moment() {
        let (mut pending, mut open) = (Pending::default(), None);
        pending.point_at(&mut open, Some(1), 0.0);
        assert_eq!(open, Some(1), "the first opens at once");
        pending.point_at(&mut open, None, 1.0);
        assert!(!pending.settle_at(&mut open, 1.0 + GRACE / 2.0));
        assert_eq!(open, Some(1));
        assert!(pending.settle_at(&mut open, 1.0 + GRACE));
        assert_eq!(open, None);
    }

    #[test]
    fn a_submenu_reached_across_other_rows_stays() {
        let (mut pending, mut open) = (Pending::default(), Some(1));
        pending.point_at(&mut open, Some(2), 0.0);
        pending.keep();
        assert!(!pending.settle_at(&mut open, 9.0));
        assert_eq!(open, Some(1));
        // Back on its own row, the way it left by is forgotten too.
        pending.point_at(&mut open, None, 10.0);
        pending.point_at(&mut open, Some(1), 10.1);
        assert!(!pending.settle_at(&mut open, 19.0));
        assert_eq!(open, Some(1));
    }
}
