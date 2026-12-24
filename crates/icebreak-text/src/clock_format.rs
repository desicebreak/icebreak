//! Message times in a pattern a plugin gives (`ui.time_options`), as
//! moment.js writes them, which is what Vencord's and BetterDiscord's
//! timestamp plugins take: `YYYY`, `YY`, `MMMM`, `MMM`, `MM`, `M`, `DD`, `D`,
//! `Do`, `dddd`, `ddd`, `HH`, `H`, `hh`, `h`, `mm`, `m`, `ss`, `s`, `A`, `a`,
//! and words in `[brackets]` as they are. One pattern per day: the same day,
//! the day before, the week before, and any other.

use std::sync::{
    RwLock,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

use chrono::{DateTime, Datelike, Local, TimeZone, Timelike};

/// The patterns for a message's time by how long ago it was sent; one left
/// out keeps Icebreak's own words for that day.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TimeFormats {
    pub same_day: Option<String>,
    pub last_day: Option<String>,
    pub last_week: Option<String>,
    pub other: Option<String>,
}

impl TimeFormats {
    pub fn is_empty(&self) -> bool {
        self.same_day.is_none()
            && self.last_day.is_none()
            && self.last_week.is_none()
            && self.other.is_none()
    }
}

static FORMATS: RwLock<Option<TimeFormats>> = RwLock::new(None);
static HAS_FORMATS: AtomicBool = AtomicBool::new(false);
static GENERATION: AtomicU64 = AtomicU64::new(0);

/// Generation counter bumped whenever [`set`] changes the active formats.
pub fn generation() -> u64 {
    GENERATION.load(Ordering::Relaxed)
}

/// Sets the patterns for what follows; none goes back to Icebreak's own.
pub fn set(formats: Option<TimeFormats>) {
    let next = formats.filter(|formats| !formats.is_empty());
    let mut guard = FORMATS
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if *guard != next {
        HAS_FORMATS.store(next.is_some(), Ordering::Release);
        *guard = next;
        GENERATION.fetch_add(1, Ordering::Relaxed);
    }
}

/// `seconds` in the pattern for its day from `now`, when a plugin gave one.
pub fn sent(seconds: u64, now: u64) -> Option<String> {
    if !HAS_FORMATS.load(Ordering::Acquire) {
        return None;
    }
    let formats = FORMATS
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let formats = formats.as_ref()?;
    sent_in(&Local, formats, seconds, now)
}

fn sent_in<Tz: TimeZone>(
    zone: &Tz,
    formats: &TimeFormats,
    seconds: u64,
    now: u64,
) -> Option<String> {
    let at = |seconds: u64| {
        DateTime::from_timestamp(i64::try_from(seconds).unwrap_or(i64::MAX), 0)
            .unwrap_or_default()
            .with_timezone(zone)
    };
    let then = at(seconds);
    let days = (at(now).date_naive() - then.date_naive()).num_days();
    let pattern = match days {
        0 => formats.same_day.as_deref(),
        1 => formats.last_day.as_deref(),
        2..=6 => formats.last_week.as_deref(),
        _ => formats.other.as_deref(),
    }?;
    Some(format(&then, pattern))
}

/// `time` in a moment.js `pattern`.
pub fn format<Tz: TimeZone>(time: &DateTime<Tz>, pattern: &str) -> String {
    use std::fmt::Write;
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    const DAYS: [&str; 7] = [
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
        "Sunday",
    ];
    let mut out = String::with_capacity(pattern.len() + 8);
    let mut rest = pattern;
    while !rest.is_empty() {
        if let Some(inner) = rest.strip_prefix('[')
            && let Some(end) = inner.find(']')
        {
            out.push_str(&inner[..end]);
            rest = &inner[end + 1..];
            continue;
        }
        // Check longest tokens first, so `MMMM` isn't read as two `MM`s.
        let consumed = match rest.as_bytes()[0] {
            b'Y' if rest.starts_with("YYYY") => {
                let _ = write!(out, "{:04}", time.year());
                4
            }
            b'M' if rest.starts_with("MMMM") => {
                out.push_str(MONTHS[time.month0() as usize]);
                4
            }
            b'd' if rest.starts_with("dddd") => {
                out.push_str(DAYS[time.weekday().num_days_from_monday() as usize]);
                4
            }
            b'M' if rest.starts_with("MMM") => {
                out.push_str(&MONTHS[time.month0() as usize][..3]);
                3
            }
            b'd' if rest.starts_with("ddd") => {
                out.push_str(&DAYS[time.weekday().num_days_from_monday() as usize][..3]);
                3
            }
            b'Y' if rest.starts_with("YY") => {
                let _ = write!(out, "{:02}", time.year().rem_euclid(100));
                2
            }
            b'M' if rest.starts_with("MM") => {
                let _ = write!(out, "{:02}", time.month());
                2
            }
            b'D' if rest.starts_with("DD") => {
                let _ = write!(out, "{:02}", time.day());
                2
            }
            b'D' if rest.starts_with("Do") => {
                let day = time.day();
                let suffix = match (day % 10, day % 100) {
                    (_, 11..=13) => "th",
                    (1, _) => "st",
                    (2, _) => "nd",
                    (3, _) => "rd",
                    _ => "th",
                };
                let _ = write!(out, "{day}{suffix}");
                2
            }
            b'H' if rest.starts_with("HH") => {
                let _ = write!(out, "{:02}", time.hour());
                2
            }
            b'h' if rest.starts_with("hh") => {
                let hour12 = match time.hour() % 12 {
                    0 => 12,
                    hour => hour,
                };
                let _ = write!(out, "{hour12:02}");
                2
            }
            b'm' if rest.starts_with("mm") => {
                let _ = write!(out, "{:02}", time.minute());
                2
            }
            b's' if rest.starts_with("ss") => {
                let _ = write!(out, "{:02}", time.second());
                2
            }
            b'M' => {
                let _ = write!(out, "{}", time.month());
                1
            }
            b'D' => {
                let _ = write!(out, "{}", time.day());
                1
            }
            b'H' => {
                let _ = write!(out, "{}", time.hour());
                1
            }
            b'h' => {
                let hour12 = match time.hour() % 12 {
                    0 => 12,
                    hour => hour,
                };
                let _ = write!(out, "{hour12}");
                1
            }
            b'm' => {
                let _ = write!(out, "{}", time.minute());
                1
            }
            b's' => {
                let _ = write!(out, "{}", time.second());
                1
            }
            b'A' => {
                out.push_str(if time.hour() < 12 { "AM" } else { "PM" });
                1
            }
            b'a' => {
                out.push_str(if time.hour() < 12 { "am" } else { "pm" });
                1
            }
            _ => 0,
        };
        if consumed > 0 {
            rest = &rest[consumed..];
            continue;
        }
        let mut chars = rest.chars();
        if let Some(c) = chars.next() {
            out.push(c);
        }
        rest = chars.as_str();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{FixedOffset, TimeZone};

    #[test]
    fn a_moment_pattern_writes_the_time_and_keeps_bracketed_words() {
        let zone = FixedOffset::east_opt(0).unwrap();
        let time = zone.with_ymd_and_hms(2026, 3, 1, 21, 5, 9).unwrap();
        assert_eq!(format(&time, "YYYY-MM-DD HH:mm:ss"), "2026-03-01 21:05:09");
        assert_eq!(
            format(&time, "dddd, MMMM Do [at] h:mm A"),
            "Sunday, March 1st at 9:05 PM"
        );
        assert_eq!(format(&time, "ddd D MMM YY"), "Sun 1 Mar 26");
    }

    #[test]
    fn each_day_takes_its_pattern_and_a_missing_one_icebreaks_own() {
        let zone = FixedOffset::east_opt(0).unwrap();
        let formats = TimeFormats {
            same_day: Some("[Today] HH:mm".into()),
            last_week: Some("dddd".into()),
            ..TimeFormats::default()
        };
        let now = zone
            .with_ymd_and_hms(2026, 3, 6, 12, 0, 0)
            .unwrap()
            .timestamp() as u64;
        let earlier = now - 3600;
        assert_eq!(
            sent_in(&zone, &formats, earlier, now).as_deref(),
            Some("Today 11:00")
        );
        assert_eq!(
            sent_in(&zone, &formats, now - 86_400, now),
            None,
            "yesterday's own"
        );
        assert_eq!(
            sent_in(&zone, &formats, now - 3 * 86_400, now).as_deref(),
            Some("Tuesday")
        );
    }
}
