//! Members' columns: what the page's width has room for, and how wide each
//! is, the same in the headings and every row.

/// The room between columns.
pub const GAP: f32 = 12.0;
/// A row's side margins.
pub const SIDE: f32 = 8.0;

/// The least a list needs to show dates, ids and signals in words.
const FULL: f32 = 1400.0;
/// The room between two lists side by side.
pub const BETWEEN: f32 = 40.0;

/// How many lists stand side by side in `room`, and how wide each is: two
/// once both have every column, rather than one with its columns far apart.
pub fn lists(room: f32) -> (usize, f32) {
    if room >= 2.0 * FULL + BETWEEN {
        (2, (room - BETWEEN) / 2.0)
    } else {
        (1, room)
    }
}

/// Each column's width; 0 leaves it out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Columns {
    pub tick: f32,
    pub name: f32,
    pub joined: f32,
    pub created: f32,
    pub method: f32,
    pub roles: f32,
    pub id: f32,
    pub signals: f32,
    pub actions: f32,
    /// The dates show under how long ago they were, and signals by name.
    pub full: bool,
}

impl Columns {
    /// The columns of a page `room` wide: a wide one has dates, ids and
    /// signals in words, and its roles take what the others leave.
    pub fn of(room: f32, method: bool) -> Self {
        let full = room >= FULL;
        let mut columns = if full {
            Self {
                tick: 20.0,
                name: 230.0,
                joined: 130.0,
                created: 136.0,
                method: 150.0,
                roles: 0.0,
                id: 156.0,
                signals: 180.0,
                actions: 68.0,
                full,
            }
        } else {
            Self {
                tick: 20.0,
                name: 190.0,
                joined: 104.0,
                created: 104.0,
                method: 110.0,
                roles: 0.0,
                id: if room >= 1150.0 { 160.0 } else { 0.0 },
                signals: 76.0,
                actions: 68.0,
                full,
            }
        };
        if !method {
            columns.method = 0.0;
        }
        let widths = [
            columns.tick,
            columns.name,
            columns.joined,
            columns.created,
            columns.method,
            columns.id,
            columns.signals,
            columns.actions,
        ];
        let shown = widths.iter().filter(|width| **width > 0.0).count() as f32;
        let left = room - 2.0 * SIDE - widths.iter().sum::<f32>() - shown * GAP;
        // Names and signals take a share of a very wide page.
        let spare = (left - 560.0).max(0.0);
        columns.name += spare * 0.2;
        columns.signals += if full { spare * 0.2 } else { 0.0 };
        columns.roles = (left - spare * if full { 0.4 } else { 0.2 }).max(80.0);
        columns
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn total(columns: &Columns) -> f32 {
        let widths = [
            columns.tick,
            columns.name,
            columns.joined,
            columns.created,
            columns.method,
            columns.roles,
            columns.id,
            columns.signals,
            columns.actions,
        ];
        let shown = widths.iter().filter(|width| **width > 0.0).count() as f32;
        2.0 * SIDE + widths.iter().sum::<f32>() + (shown - 1.0) * GAP
    }

    #[test]
    fn columns_fill_the_page_and_a_wide_one_has_more() {
        for room in [898.0, 1200.0, 1538.0, 2200.0, 3058.0] {
            for method in [true, false] {
                let columns = Columns::of(room, method);
                assert!((total(&columns) - room).abs() < 1.0, "{room}: {columns:?}");
            }
        }
        assert_eq!(Columns::of(898.0, true).id, 0.0);
        let (count, width) = lists(3058.0);
        let columns = Columns::of(width, true);
        assert!(count == 2 && columns.full && columns.roles > 250.0);
        assert_eq!(lists(2200.0), (1, 2200.0));
    }
}
