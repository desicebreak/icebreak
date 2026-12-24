//! Message times and days in the local time zone and the chosen date format.

use std::sync::atomic::{AtomicU8, Ordering};

use chrono::{DateTime, Datelike, Local, TimeZone, Timelike};

use crate::i18n::{Language, language, named, tr_ctx_in, tr_in};

/// How a date's day, month and year are ordered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateFormat {
    /// `20/10/2026`, `20 October 2026`.
    DayMonthYear,
    /// `10/20/2026`, `October 20, 2026`.
    MonthDayYear,
    /// `2026-10-20`.
    YearMonthDay,
}

impl DateFormat {
    pub const ALL: [DateFormat; 3] = [
        DateFormat::DayMonthYear,
        DateFormat::MonthDayYear,
        DateFormat::YearMonthDay,
    ];

    /// Translated dates follow the locale. English keeps the clock-based default.
    pub fn default_for(twelve_hour: bool) -> Self {
        language().date_order().unwrap_or(if twelve_hour {
            Self::MonthDayYear
        } else {
            Self::DayMonthYear
        })
    }

    /// The pattern a date in digits follows, such as `{day}/{month}/{year}`,
    /// in the language: German writes `{day}.{month}.{year}`.
    fn short(self, language: Language) -> &'static str {
        tr_ctx_in(
            language,
            "short date",
            match self {
                Self::DayMonthYear => "{day}/{month}/{year}",
                Self::MonthDayYear => "{month}/{day}/{year}",
                Self::YearMonthDay => "{year}-{month}-{day}",
            },
        )
    }

    /// The pattern a date in words follows, such as `{day} {month} {year}`.
    fn words(self, language: Language) -> &'static str {
        tr_ctx_in(
            language,
            "long date",
            match self {
                Self::DayMonthYear => "{day} {month} {year}",
                Self::MonthDayYear => "{month} {day}, {year}",
                Self::YearMonthDay => "{year}-{month}-{day}",
            },
        )
    }

    /// Discord's `<t:…>` timestamps in digits, in English.
    pub fn numeric(self) -> &'static str {
        match self {
            Self::DayMonthYear => "%d/%m/%Y",
            Self::MonthDayYear => "%m/%d/%Y",
            Self::YearMonthDay => "%Y-%m-%d",
        }
    }

    /// Discord's `<t:…>` timestamps in words, in English.
    pub fn long(self) -> &'static str {
        match self {
            Self::DayMonthYear => "%-d %B %Y",
            Self::MonthDayYear => "%B %-d, %Y",
            Self::YearMonthDay => "%Y-%m-%d",
        }
    }
}

const AUTO_FORMAT: u8 = 0;
static FORMAT: AtomicU8 = AtomicU8::new(AUTO_FORMAT);

/// With no explicit choice, dates follow the language and clock.
pub fn set_date_format(format: Option<DateFormat>) {
    let format = format.map_or(AUTO_FORMAT, |format| {
        DateFormat::ALL
            .iter()
            .position(|&f| f == format)
            .unwrap_or(0) as u8
            + 1
    });
    FORMAT.store(format, Ordering::Relaxed);
}

/// The date format the setting chose, or the language's own.
pub fn format_for(twelve_hour: bool) -> DateFormat {
    match FORMAT.load(Ordering::Relaxed) {
        AUTO_FORMAT => DateFormat::default_for(twelve_hour),
        chosen => DateFormat::ALL[usize::from(chosen - 1).min(2)],
    }
}

/// A phrase of the catalog with its `{time}`, `{weekday}` and `{day}` filled in,
/// in `language`.
fn phrase(language: Language, text: &'static str, time: &str, weekday: &str, day: &str) -> String {
    named(
        tr_in(language, text),
        &[("time", &time), ("weekday", &weekday), ("day", &day)],
    )
}

/// A weekday's name in `language`.
fn weekday_name(weekday: chrono::Weekday, language: Language) -> &'static str {
    use chrono::Weekday::*;
    tr_ctx_in(
        language,
        "weekday",
        match weekday {
            Mon => "Monday",
            Tue => "Tuesday",
            Wed => "Wednesday",
            Thu => "Thursday",
            Fri => "Friday",
            Sat => "Saturday",
            Sun => "Sunday",
        },
    )
}

/// A month's name in `language`.
fn month_name(month: u32, language: Language) -> &'static str {
    tr_ctx_in(
        language,
        "month",
        match month.clamp(1, 12) {
            1 => "January",
            2 => "February",
            3 => "March",
            4 => "April",
            5 => "May",
            6 => "June",
            7 => "July",
            8 => "August",
            9 => "September",
            10 => "October",
            11 => "November",
            _ => "December",
        },
    )
}

/// A date in the pattern `dates` gives in the current language: in digits
/// (`20/10/2026`) or with the month named (`20 October 2026`).
fn date_text<Tz: TimeZone>(then: &DateTime<Tz>, dates: DateFormat, in_words: bool) -> String {
    let language = language();
    // Year first stays in digits, as ISO writes it, even where the others use words.
    if in_words && dates != DateFormat::YearMonthDay {
        named(
            dates.words(language),
            &[
                ("day", &then.day()),
                ("month", &month_name(then.month(), language)),
                ("year", &then.year()),
            ],
        )
    } else {
        named(
            dates.short(language),
            &[
                ("day", &format_args!("{:02}", then.day())),
                ("month", &format_args!("{:02}", then.month())),
                ("year", &then.year()),
            ],
        )
    }
}

/// Now, in Unix milliseconds.
pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}

/// The clock time of a Unix time, such as `14:05`.
pub fn time(seconds: u64) -> String {
    time_on(seconds, false)
}

/// The clock time of a Unix time on a 24-hour clock, such as `21:41`, or a 12-hour one,
/// such as `9:41 PM`.
pub fn time_on(seconds: u64, twelve_hour: bool) -> String {
    time_in(&Local, seconds, twelve_hour, false)
}

/// The calendar date of a Unix time, such as `3 October 2026`; empty when unknown.
pub fn day(seconds: u64) -> String {
    if seconds == 0 {
        return String::new();
    }
    day_in(&Local, seconds, format_for(false))
}

/// A profile's date as Discord's client writes it, such as `Nov 5, 2026`,
/// whatever the date format chosen; empty when unknown.
pub fn profile_day(seconds: u64) -> String {
    if seconds == 0 {
        return String::new();
    }
    profile_day_in(&Local, seconds)
}

/// A month as Discord's client writes when a server was made, such as
/// `Nov 2026`; empty when unknown.
pub fn month(seconds: u64) -> String {
    if seconds == 0 {
        return String::new();
    }
    month_in(&Local, seconds)
}

fn month_in<Tz: TimeZone>(zone: &Tz, seconds: u64) -> String
where
    Tz::Offset: std::fmt::Display,
{
    at(zone, seconds).format("%b %Y").to_string()
}

fn profile_day_in<Tz: TimeZone>(zone: &Tz, seconds: u64) -> String
where
    Tz::Offset: std::fmt::Display,
{
    at(zone, seconds).format("%b %-d, %Y").to_string()
}

pub fn time_with_seconds(seconds: u64) -> String {
    time_in(&Local, seconds, false, true)
}

fn time_in<Tz: TimeZone>(zone: &Tz, seconds: u64, twelve_hour: bool, with_seconds: bool) -> String
where
    Tz::Offset: std::fmt::Display,
{
    time_of(&at(zone, seconds), twelve_hour, with_seconds)
}

fn time_of<Tz: TimeZone>(then: &DateTime<Tz>, twelve_hour: bool, with_seconds: bool) -> String
where
    Tz::Offset: std::fmt::Display,
{
    let format = match (twelve_hour, with_seconds) {
        (true, false) => "%-I:%M",
        (true, true) => "%-I:%M:%S",
        (false, false) => "%H:%M",
        (false, true) => "%H:%M:%S",
    };
    let time = then.format(format).to_string();
    if !twelve_hour {
        return time;
    }
    // AM and PM, worded and placed as the language does.
    let language = language();
    let period = tr_ctx_in(
        language,
        "period",
        if then.hour12().0 { "PM" } else { "AM" },
    );
    named(
        tr_ctx_in(language, "12-hour time", "{time} {period}"),
        &[("time", &time), ("period", &period)],
    )
}

/// When a Unix time is from `now`, as Discord's client words an audit log
/// entry's: `Today at 21:41`, `Yesterday at …`, `Last Monday at …` within
/// the week before, `Tomorrow at …` or the weekday within the week after,
/// and its [`day`] beyond.
pub fn calendar(seconds: u64, now: u64, twelve_hour: bool) -> String {
    calendar_in(&Local, seconds, now, twelve_hour, format_for(twelve_hour))
}

fn calendar_in<Tz: TimeZone>(
    zone: &Tz,
    seconds: u64,
    now: u64,
    twelve_hour: bool,
    dates: DateFormat,
) -> String
where
    Tz::Offset: std::fmt::Display,
{
    near_in(zone, seconds, now, twelve_hour).unwrap_or_else(|| day_in(zone, seconds, dates))
}

/// [`calendar`]'s words within a week of `now`; none beyond.
fn near_in<Tz: TimeZone>(zone: &Tz, seconds: u64, now: u64, twelve_hour: bool) -> Option<String>
where
    Tz::Offset: std::fmt::Display,
{
    let then = at(zone, seconds);
    let days = (then.date_naive() - at(zone, now).date_naive()).num_days();
    let time = time_of(&then, twelve_hour, false);
    let language = language();
    let weekday = weekday_name(then.weekday(), language);
    let say = |text: &'static str| phrase(language, text, &time, weekday, "");
    Some(match days {
        0 => say("Today at {time}"),
        -1 => say("Yesterday at {time}"),
        1 => say("Tomorrow at {time}"),
        -6..=-2 => say("Last {weekday} at {time}"),
        2..=6 => say("{weekday} at {time}"),
        _ => return None,
    })
}

/// When a scheduled event runs, from `now`: its start as [`calendar`]
/// words it, but with the time on any day, such as `14 November 2026 at
/// 21:00`, and its end after a dash, as a time on the same day or a
/// day and time on another.
pub fn event(starts: u64, ends: Option<u64>, now: u64, twelve_hour: bool) -> String {
    event_in(
        &Local,
        starts,
        ends,
        now,
        twelve_hour,
        format_for(twelve_hour),
    )
}

fn event_in<Tz: TimeZone>(
    zone: &Tz,
    starts: u64,
    ends: Option<u64>,
    now: u64,
    twelve_hour: bool,
    dates: DateFormat,
) -> String
where
    Tz::Offset: std::fmt::Display,
{
    let when = |seconds: u64| {
        near_in(zone, seconds, now, twelve_hour).unwrap_or_else(|| {
            let then = at(zone, seconds);
            let time = time_of(&then, twelve_hour, false);
            let day = date_text(&then, dates, true);
            phrase(language(), "{day} at {time}", &time, "", &day)
        })
    };
    let start = when(starts);
    match ends.filter(|&ends| ends > starts) {
        Some(ends) if at(zone, ends).date_naive() == at(zone, starts).date_naive() => {
            format!("{start} – {}", time_in(zone, ends, twelve_hour, false))
        }
        Some(ends) => format!("{start} – {}", when(ends)),
        None => start,
    }
}

/// When a message was sent, as Discord's client stamps it from `now`: its
/// time today, such as `21:41`, `Yesterday at …` or `Tomorrow at …`, and
/// the date before the time on other days, `20/10/2026, 21:41` on a 24-hour
/// clock and `10/20/2026, 9:41 PM` on a 12-hour one, as British and American
/// English write it, unless a date format is chosen.
pub fn sent(seconds: u64, now: u64, twelve_hour: bool, with_seconds: bool) -> String {
    // A plugin's pattern for that day, when one gave one.
    if let Some(sent) = crate::clock_format::sent(seconds, now) {
        return sent;
    }
    sent_in(
        &Local,
        seconds,
        now,
        twelve_hour,
        with_seconds,
        format_for(twelve_hour),
    )
}

fn sent_in<Tz: TimeZone>(
    zone: &Tz,
    seconds: u64,
    now: u64,
    twelve_hour: bool,
    with_seconds: bool,
    dates: DateFormat,
) -> String
where
    Tz::Offset: std::fmt::Display,
{
    let then = at(zone, seconds);
    let days = (then.date_naive() - at(zone, now).date_naive()).num_days();
    let time = time_of(&then, twelve_hour, with_seconds);
    match days {
        0 => time,
        -1 => phrase(language(), "Yesterday at {time}", &time, "", ""),
        1 => phrase(language(), "Tomorrow at {time}", &time, "", ""),
        _ => {
            let date = date_text(&then, dates, false);
            match dates {
                DateFormat::YearMonthDay => format!("{date} {time}"),
                _ => format!("{date}, {time}"),
            }
        }
    }
}

/// When a forwarded message's original was sent, as Discord's client words
/// it under the forward: its time today, `Yesterday at …`, the weekday
/// within the week before, and the date alone beyond, such as `04/10/2026`.
pub fn forwarded(seconds: u64, now: u64, twelve_hour: bool) -> String {
    forwarded_in(&Local, seconds, now, twelve_hour, format_for(twelve_hour))
}

fn forwarded_in<Tz: TimeZone>(
    zone: &Tz,
    seconds: u64,
    now: u64,
    twelve_hour: bool,
    dates: DateFormat,
) -> String
where
    Tz::Offset: std::fmt::Display,
{
    let then = at(zone, seconds);
    let days = (then.date_naive() - at(zone, now).date_naive()).num_days();
    match days {
        0 => time_of(&then, twelve_hour, false),
        -1 => {
            let time = time_of(&then, twelve_hour, false);
            phrase(language(), "Yesterday at {time}", &time, "", "")
        }
        days if days > -7 => weekday_name(then.weekday(), language()).to_owned(),
        _ => date_text(&then, dates, false),
    }
}

/// How long something that started at `started` has gone on at `now`, both
/// in Unix seconds, to the minute, as a busy voice channel's row shows it:
/// `<1m`, `42m`, `1h 05m`, `2d 3h`. A start after `now`, from a clock that's
/// a little behind Discord's, has only begun.
pub fn lasted(started: u64, now: u64) -> String {
    let minutes = now.saturating_sub(started) / 60;
    let (days, hours, minutes) = (minutes / (24 * 60), minutes / 60 % 24, minutes % 60);
    match (days, hours, minutes) {
        (0, 0, 0) => "<1m".to_owned(),
        (0, 0, minutes) => format!("{minutes}m"),
        (0, hours, minutes) => format!("{hours}h {minutes:02}m"),
        (days, hours, _) => format!("{days}d {hours}h"),
    }
}

const DATE_CACHE_SETS: usize = 32;
const DATE_BUCKET_SECS: u64 = 900;
// Modern Unix range: after Liberia's 1972 offset alignment (all IANA UTC
// offsets and DST transitions are multiples of 15 minutes) through year 9999.
const DATE_CACHE_MIN_SECS: u64 = 100_000_000;
const DATE_CACHE_MAX_SECS: u64 = 253_402_300_799;

type DateCacheSet = [(u64, Option<chrono::NaiveDate>); 2];
type DateCacheTable = [DateCacheSet; DATE_CACHE_SETS];

thread_local! {
    static DATE_CACHE: std::cell::RefCell<DateCacheTable> =
        const { std::cell::RefCell::new([[(0, None); 2]; DATE_CACHE_SETS]) };
}

/// The local calendar date of a Unix time, which [`day`] names; none when unknown.
pub fn date(seconds: u64) -> Option<chrono::NaiveDate> {
    if seconds == 0 {
        return None;
    }
    if !(DATE_CACHE_MIN_SECS..=DATE_CACHE_MAX_SECS).contains(&seconds) {
        return Some(at(&Local, seconds).date_naive());
    }
    let bucket = seconds / DATE_BUCKET_SECS;
    let set = (bucket.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 59) as usize;
    DATE_CACHE.with(|cache| {
        let mut sets = cache.borrow_mut();
        let slot = &mut sets[set];
        if slot[0].0 == bucket
            && let Some(date) = slot[0].1
        {
            return Some(date);
        }
        if slot[1].0 == bucket
            && let Some(date) = slot[1].1
        {
            slot.swap(0, 1);
            return Some(date);
        }
        let date = at(&Local, seconds).date_naive();
        slot[1] = slot[0];
        slot[0] = (bucket, Some(date));
        Some(date)
    })
}

fn day_in<Tz: TimeZone>(zone: &Tz, seconds: u64, dates: DateFormat) -> String
where
    Tz::Offset: std::fmt::Display,
{
    date_text(&at(zone, seconds), dates, true)
}

fn at<Tz: TimeZone>(zone: &Tz, seconds: u64) -> DateTime<Tz> {
    let utc =
        DateTime::from_timestamp(i64::try_from(seconds).unwrap_or(i64::MAX), 0).unwrap_or_default();
    utc.with_timezone(zone)
}

#[cfg(test)]
mod tests;
