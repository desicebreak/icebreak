use chrono::FixedOffset;

use super::*;

#[test]
fn says_how_long_a_voice_session_has_gone_on() {
    let start = 1_767_225_600;
    assert_eq!(lasted(start, start), "<1m");
    assert_eq!(lasted(start, start + 59), "<1m");
    assert_eq!(lasted(start, start + 60), "1m");
    assert_eq!(lasted(start, start + 42 * 60 + 30), "42m");
    assert_eq!(lasted(start, start + 3600 + 5 * 60), "1h 05m");
    assert_eq!(lasted(start, start + 23 * 3600 + 59 * 60 + 59), "23h 59m");
    assert_eq!(
        lasted(start, start + 2 * 86_400 + 3 * 3600 + 7 * 60),
        "2d 3h"
    );
    assert_eq!(lasted(start, start - 5), "<1m", "a clock behind Discord's");
}

#[test]
fn a_profiles_dates_read_as_discords() {
    // 2026-11-05 12:00 UTC.
    let utc = FixedOffset::east_opt(0).unwrap();
    assert_eq!(profile_day_in(&utc, 1_793_880_000), "Nov 5, 2026");
    assert_eq!(profile_day(0), "");
    assert_eq!(month_in(&utc, 1_793_880_000), "Nov 2026");
    assert_eq!(month(0), "");
}

#[test]
fn times_and_days_follow_the_time_zone() {
    // 2026-10-06 23:30 UTC.
    let seconds = 1_791_329_400;
    let utc = FixedOffset::east_opt(0).unwrap();
    let plus_two = FixedOffset::east_opt(2 * 3600).unwrap();
    assert_eq!(time_in(&utc, seconds, false, false), "23:30");
    assert_eq!(time_in(&utc, seconds, true, false), "11:30 PM");
    assert_eq!(time_in(&utc, seconds + 5, false, true), "23:30:05");
    assert_eq!(time_in(&utc, seconds + 5, true, true), "11:30:05 PM");
    assert_eq!(
        day_in(&utc, seconds, DateFormat::DayMonthYear),
        "6 October 2026"
    );
    assert_eq!(time_in(&plus_two, seconds, false, false), "01:30");
    assert_eq!(time_in(&plus_two, seconds, true, false), "1:30 AM");
    assert_eq!(
        day_in(&plus_two, seconds, DateFormat::DayMonthYear),
        "7 October 2026"
    );
    assert_eq!(day(0), "");
}

#[test]
fn calendar_times_count_days_as_discords_client_does() {
    // Tuesday 2026-10-06 23:30 UTC.
    let now = 1_791_329_400;
    let utc = FixedOffset::east_opt(0).unwrap();
    let day = 86_400;
    assert_eq!(
        calendar_in(&utc, now - 60, now, false, DateFormat::DayMonthYear),
        "Today at 23:29"
    );
    assert_eq!(
        calendar_in(&utc, now - day, now, true, DateFormat::DayMonthYear),
        "Yesterday at 11:30 PM"
    );
    assert_eq!(
        calendar_in(&utc, now - 6 * day, now, false, DateFormat::DayMonthYear),
        "Last Wednesday at 23:30"
    );
    assert_eq!(
        calendar_in(&utc, now - 7 * day, now, false, DateFormat::DayMonthYear),
        "29 September 2026"
    );
    assert_eq!(
        calendar_in(&utc, now + day, now, false, DateFormat::DayMonthYear),
        "Tomorrow at 23:30"
    );
    assert_eq!(
        calendar_in(&utc, now + 4 * day, now, false, DateFormat::DayMonthYear),
        "Saturday at 23:30"
    );
}

#[test]
fn event_times_give_the_time_on_any_day_and_the_end() {
    // Tuesday 2026-10-06 23:30 UTC.
    let now = 1_791_329_400;
    let utc = FixedOffset::east_opt(0).unwrap();
    let (hour, day) = (3_600, 86_400);
    assert_eq!(
        event_in(&utc, now + day, None, now, false, DateFormat::DayMonthYear),
        "Tomorrow at 23:30"
    );
    assert_eq!(
        event_in(
            &utc,
            now + 10 * day,
            None,
            now,
            true,
            DateFormat::DayMonthYear
        ),
        "16 October 2026 at 11:30 PM",
        "a week away or more still says when"
    );
    let starts = now + 10 * day - 2 * hour;
    assert_eq!(
        event_in(
            &utc,
            starts,
            Some(starts + hour),
            now,
            false,
            DateFormat::DayMonthYear
        ),
        "16 October 2026 at 21:30 – 22:30"
    );
    assert_eq!(
        event_in(
            &utc,
            now + day,
            Some(now + day + hour),
            now,
            false,
            DateFormat::DayMonthYear
        ),
        "Tomorrow at 23:30 – Thursday at 00:30",
        "an end on another day says which"
    );
    assert_eq!(
        event_in(
            &utc,
            now + day,
            Some(now + day),
            now,
            false,
            DateFormat::DayMonthYear
        ),
        "Tomorrow at 23:30"
    );
}

#[test]
fn sent_times_show_the_date_on_other_days_as_discords_client_does() {
    // Tuesday 2026-10-06 23:30 UTC.
    let now = 1_791_329_400;
    let utc = FixedOffset::east_opt(0).unwrap();
    let day = 86_400;
    assert_eq!(
        sent_in(&utc, now - 60, now, false, false, DateFormat::DayMonthYear),
        "23:29"
    );
    assert_eq!(
        sent_in(&utc, now - 55, now, true, true, DateFormat::MonthDayYear),
        "11:29:05 PM"
    );
    assert_eq!(
        sent_in(&utc, now - day, now, true, false, DateFormat::MonthDayYear),
        "Yesterday at 11:30 PM"
    );
    assert_eq!(
        sent_in(
            &utc,
            now - 2 * day,
            now,
            false,
            false,
            DateFormat::DayMonthYear
        ),
        "04/10/2026, 23:30"
    );
    assert_eq!(
        sent_in(
            &utc,
            now - 2 * day,
            now,
            true,
            false,
            DateFormat::MonthDayYear
        ),
        "10/04/2026, 11:30 PM"
    );
    assert_eq!(
        sent_in(&utc, now + day, now, false, false, DateFormat::DayMonthYear),
        "Tomorrow at 23:30"
    );
    // Days turn at local midnight: two hours east, two hours ago was yesterday.
    let plus_two = FixedOffset::east_opt(2 * 3600).unwrap();
    assert_eq!(
        sent_in(
            &utc,
            now - 7200,
            now,
            false,
            false,
            DateFormat::DayMonthYear
        ),
        "21:30"
    );
    assert_eq!(
        sent_in(
            &plus_two,
            now - 7200,
            now,
            false,
            false,
            DateFormat::DayMonthYear
        ),
        "Yesterday at 23:30"
    );
}

#[test]
fn forwarded_times_name_the_day_as_discords_client_does() {
    // Tuesday 2026-10-06 23:30 UTC.
    let now = 1_791_329_400;
    let utc = FixedOffset::east_opt(0).unwrap();
    let day = 86_400;
    let at = |seconds, twelve_hour, dates| forwarded_in(&utc, seconds, now, twelve_hour, dates);
    assert_eq!(at(now - 60, false, DateFormat::DayMonthYear), "23:29");
    assert_eq!(
        at(now - day, true, DateFormat::MonthDayYear),
        "Yesterday at 11:30 PM"
    );
    assert_eq!(at(now - 2 * day, false, DateFormat::DayMonthYear), "Sunday");
    assert_eq!(
        at(now - 6 * day, false, DateFormat::DayMonthYear),
        "Wednesday"
    );
    assert_eq!(
        at(now - 7 * day, false, DateFormat::DayMonthYear),
        "29/09/2026"
    );
    assert_eq!(
        at(now - 7 * day, true, DateFormat::MonthDayYear),
        "09/29/2026"
    );
}

#[test]
fn german_dates_stay_day_first_on_a_twelve_hour_clock() {
    use crate::i18n::pin_language;

    pin_language(Some(Language::from_code("de").unwrap()));
    let default = DateFormat::default_for(true);
    assert_eq!(default, DateFormat::DayMonthYear);
    let now = 1_791_329_400;
    let utc = FixedOffset::east_opt(0).unwrap();
    let forwarded = |days: u64, dates| forwarded_in(&utc, now - days * 86_400, now, false, dates);
    assert_eq!(forwarded(1, default), "Gestern um 23:30 Uhr");
    assert_eq!(forwarded(2, default), "Sonntag");
    assert_eq!(forwarded(7, default), "29.09.2026");
    assert_eq!(forwarded(7, DateFormat::MonthDayYear), "09/29/2026");
    pin_language(None);
}

#[test]
fn dates_follow_the_chosen_format() {
    // Tuesday 2026-10-06 23:30 UTC.
    let now = 1_791_329_400;
    let then = now - 2 * 86_400;
    let utc = FixedOffset::east_opt(0).unwrap();
    let sent = |dates| sent_in(&utc, then, now, false, false, dates);
    assert_eq!(sent(DateFormat::DayMonthYear), "04/10/2026, 23:30");
    assert_eq!(sent(DateFormat::MonthDayYear), "10/04/2026, 23:30");
    assert_eq!(sent(DateFormat::YearMonthDay), "2026-10-04 23:30");
    assert_eq!(
        day_in(&utc, then, DateFormat::MonthDayYear),
        "October 4, 2026"
    );
    assert_eq!(day_in(&utc, then, DateFormat::YearMonthDay), "2026-10-04");
    assert_eq!(
        calendar_in(&utc, now - 9 * 86_400, now, false, DateFormat::YearMonthDay),
        "2026-09-27"
    );
    // Five and a half hours east, the half hour carries into the next day.
    let india = FixedOffset::east_opt(330 * 60).unwrap();
    assert_eq!(
        sent_in(&india, then, now, false, false, DateFormat::YearMonthDay),
        "2026-10-05 05:00"
    );
}
