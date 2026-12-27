//! A month's days, Sunday first, each from Discord's first day to today a
//! button that picks it; arrows to the months before and after.

use chrono::{Datelike, NaiveDate};
use icebreak_rune_kit::icons;
use icebreak_text::i18n::tr;
use rune::{El, col, el, row, text};

use icebreak_rune_kit::{look::type_, window::Window};

/// The first day the calendar offers: Discord's first.
const FIRST_DAY: (i32, u32, u32) = (2015, 5, 15);

/// The month shown with nothing chosen: this one.
pub(super) fn this_month() -> (i32, u32) {
    let today = chrono::Local::now().date_naive();
    (today.year(), today.month())
}

/// `(year, month)` as the calendar's heading says it.
fn heading(first: NaiveDate) -> String {
    first.format("%B %Y").to_string()
}

pub(super) fn view(
    w: &Window,
    key: &str,
    (year, month): (i32, u32),
    on_day: fn(&mut Window, NaiveDate),
    on_month: fn(&mut Window, i32),
) -> El {
    let look = &w.look;
    let today = chrono::Local::now().date_naive();
    let first_day = NaiveDate::from_ymd_opt(FIRST_DAY.0, FIRST_DAY.1, FIRST_DAY.2)
        .expect("Discord's first day");
    let Some(first) = NaiveDate::from_ymd_opt(year, month, 1) else {
        return el();
    };
    let arrow = |glyph: &'static rune::Icon, by: i32, shown: bool| -> El {
        if !shown {
            return el().size(24.0, 24.0);
        }
        let label = if by < 0 {
            tr("Previous month")
        } else {
            tr("Next month")
        };
        row()
            .key(format!("{key}/month{by}"))
            .role("button")
            .label(label)
            .help(label)
            .focusable(true)
            .size(24.0, 24.0)
            .center()
            .radius(4.0)
            .hover(look.hover)
            .child(icons::draw(glyph, 18.0, look.secondary))
            .on_press(move |w: &mut Window| on_month(w, by))
    };
    let head = row()
        .w_full()
        .items_center()
        .child(arrow(
            &icons::CHEVRON_LEFT,
            -1,
            (year, month) > (first_day.year(), first_day.month()),
        ))
        .child(
            row()
                .grow(1.0)
                .center()
                .child(text(heading(first)).font(type_::NAME).color(look.text)),
        )
        .child(arrow(
            &icons::CHEVRON_RIGHT,
            1,
            (year, month) < (today.year(), today.month()),
        ));
    let mut names = row().w_full();
    for name in ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"] {
        names = names.child(
            row()
                .grow(1.0)
                .h(20.0)
                .center()
                .child(text(name).font(type_::SMALL).color(look.muted)),
        );
    }
    let mut weeks = col().w_full().gap(2.0).child(names);
    let lead = i64::from(first.weekday().num_days_from_sunday());
    let start = first - chrono::Duration::days(lead);
    let next = if month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1)
    }
    .unwrap_or(first);
    for week in 0..6 {
        if start + chrono::Duration::days(week * 7) >= next {
            break;
        }
        let mut days = row().w_full();
        for weekday in 0..7 {
            let day = start + chrono::Duration::days(week * 7 + weekday);
            let shown = day.month() == month;
            let open = shown && day >= first_day && day <= today;
            let ink = if !shown {
                look.raised
            } else if open {
                look.text
            } else {
                look.faint
            };
            let mut cell = row()
                .grow(1.0)
                .h(30.0)
                .center()
                .radius(4.0)
                .child(text(day.day().to_string()).font(type_::SMALL).color(ink));
            if day == today && shown {
                cell = cell.fill(look.accent.alpha(0.25));
            }
            if open {
                cell = cell
                    .key(format!("{key}/day/{}", day.format("%Y-%m-%d")))
                    .role("button")
                    .label(day.format("%Y-%m-%d").to_string())
                    .focusable(true)
                    .hover(look.hover)
                    .on_press(move |w: &mut Window| on_day(w, day));
            }
            days = days.child(cell);
        }
        weeks = weeks.child(days);
    }
    col().w_full().gap(6.0).child(head).child(weeks)
}
