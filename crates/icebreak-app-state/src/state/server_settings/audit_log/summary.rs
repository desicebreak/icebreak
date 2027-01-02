//! What the loaded entries come to: the list's days, and who did how much
//! of what, worked out once as entries arrive, not as they're drawn.

use super::*;
use chrono::{Days, NaiveDate, TimeZone};
use icebreak_text::clock;

/// A line of the list: a day's heading, or a row by its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuditItem {
    /// When the day's first row was, in Unix seconds, and its entries.
    Day(u64, u32),
    Row(u32),
}

/// A day of the chart, and how many entries it has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AuditDay {
    /// A time on the day, in Unix seconds: of its first row in the list, as
    /// [`AuditItem::Day`] has it, or noon on a day without any.
    pub at: u64,
    pub entries: u32,
}

/// Who did how much, and which kinds of action, in the newest entries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AuditSummary {
    pub entries: u32,
    /// When its oldest and newest entries were, in Unix seconds.
    pub from: u64,
    pub to: u64,
    /// By place in [`AuditLogPage::actors`], most first.
    pub people: Vec<(u32, u32)>,
    /// Entries no one's name is on, such as AutoMod's.
    pub nobody: u32,
    /// By action number, most first.
    pub actions: Vec<(u16, u32)>,
}

impl AuditSummary {
    pub fn of(rows: &[Arc<AuditRow>]) -> Self {
        let (mut people, mut actions) = (HashMap::new(), HashMap::new());
        let mut summary = Self {
            from: rows.last().map_or(0, |row| row.start),
            to: rows.first().map_or(0, |row| row.end),
            ..Self::default()
        };
        for row in rows {
            let entries = u32::from(row.entries);
            summary.entries += entries;
            *actions.entry(row.action).or_default() += entries;
            match row.actor {
                Some(actor) => *people.entry(actor).or_default() += entries,
                None => summary.nobody += entries,
            }
        }
        summary.people = most_first(people);
        summary.actions = most_first(actions);
        summary
    }
}

fn most_first<T: Ord + Copy>(counts: HashMap<T, u32>) -> Vec<(T, u32)> {
    let mut counts: Vec<_> = counts.into_iter().collect();
    counts.sort_by_key(|&(what, count)| (std::cmp::Reverse(count), what));
    counts
}

/// The rows under their days, newest first.
pub fn by_day(rows: &[Arc<AuditRow>]) -> Vec<AuditItem> {
    let mut items = Vec::with_capacity(rows.len() + 8);
    let (mut day, mut heading) = (None, 0);
    for (index, row) in (0..).zip(rows) {
        let date = clock::date(row.start);
        if index == 0 || date != day {
            day = date;
            heading = items.len();
            items.push(AuditItem::Day(row.start, 0));
        }
        if let AuditItem::Day(_, entries) = &mut items[heading] {
            *entries += u32::from(row.entries);
        }
        items.push(AuditItem::Row(index));
    }
    items
}

/// The days of `items`, oldest first, with those between that have none.
pub fn days(items: &[AuditItem]) -> Vec<AuditDay> {
    let mut days: Vec<AuditDay> = Vec::new();
    let mut before: Option<NaiveDate> = None;
    for item in items.iter().rev() {
        let AuditItem::Day(at, entries) = *item else {
            continue;
        };
        let Some(date) = clock::date(at) else {
            continue;
        };
        while let Some(next) = before.and_then(|day| day.checked_add_days(Days::new(1)))
            && next < date
        {
            days.push(AuditDay {
                at: noon(next),
                entries: 0,
            });
            before = Some(next);
        }
        days.push(AuditDay { at, entries });
        before = Some(date);
    }
    days
}

fn noon(day: NaiveDate) -> u64 {
    day.and_hms_opt(12, 0, 0)
        .and_then(|noon| chrono::Local.from_local_datetime(&noon).earliest())
        .and_then(|noon| u64::try_from(noon.timestamp()).ok())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(start: u64, actor: Option<u32>, action: u16, entries: u16) -> Arc<AuditRow> {
        Arc::new(AuditRow {
            id: start,
            actor,
            action,
            entries,
            start,
            end: start,
            ..AuditRow::default()
        })
    }

    #[test]
    fn a_summary_counts_every_entry_of_each_person_and_action() {
        let rows = [
            row(900, Some(1), 20, 1),
            row(800, Some(0), 24, 3),
            row(700, None, 143, 1),
            row(600, Some(1), 24, 1),
        ];
        let summary = AuditSummary::of(&rows);
        assert_eq!(
            (summary.entries, summary.from, summary.to, summary.nobody),
            (6, 600, 900, 1)
        );
        assert_eq!(summary.people, [(0, 3), (1, 2)]);
        assert_eq!(summary.actions, [(24, 4), (20, 1), (143, 1)]);
    }

    #[test]
    fn rows_go_under_their_days_and_the_chart_has_the_empty_days_too() {
        let day = 86_400;
        // Noon, in any time zone a day apart from the next.
        let noon = 1_790_000_000 / day * day + day / 2;
        let rows = [
            row(noon, Some(0), 20, 2),
            row(noon - 60, Some(0), 20, 1),
            row(noon - 3 * day, Some(0), 20, 1),
        ];
        let items = by_day(&rows);
        assert_eq!(
            items,
            [
                AuditItem::Day(noon, 3),
                AuditItem::Row(0),
                AuditItem::Row(1),
                AuditItem::Day(noon - 3 * day, 1),
                AuditItem::Row(2),
            ]
        );
        let counts: Vec<u32> = days(&items).iter().map(|day| day.entries).collect();
        assert_eq!(counts, [1, 0, 0, 3]);
        assert!(days(&[]).is_empty());
    }
}
