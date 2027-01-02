//! A day and a time as someone types them, in this computer's time zone.

use chrono::{Local, NaiveDate, NaiveTime, TimeZone};

/// The moment `day` (`2027-01-31`) and `time` (`20:00`, `8:00 PM`, `8 pm`)
/// name here, in Unix milliseconds; none for anything else.
pub fn typed(day: &str, time: &str) -> Option<u64> {
    let day = NaiveDate::parse_from_str(day.trim(), "%Y-%m-%d").ok()?;
    let at = Local.from_local_datetime(&day.and_time(clock(time)?));
    u64::try_from(at.earliest()?.timestamp_millis()).ok()
}

fn clock(time: &str) -> Option<NaiveTime> {
    let time = time.trim().to_ascii_uppercase();
    let (digits, half) = match (time.strip_suffix("AM"), time.strip_suffix("PM")) {
        (Some(digits), _) => (digits.trim_end(), Some(0)),
        (_, Some(digits)) => (digits.trim_end(), Some(12)),
        _ => (time.as_str(), None),
    };
    let (hour, minute) = digits.split_once([':', '.']).unwrap_or((digits, "0"));
    let (hour, minute) = (hour.parse::<u32>().ok()?, minute.parse().ok()?);
    let hour = match half {
        Some(half) if (1..=12).contains(&hour) => hour % 12 + half,
        Some(_) => return None,
        None => hour,
    };
    NaiveTime::from_hms_opt(hour, minute, 0)
}

/// How [`typed`] reads `ms` back: its day, and its time on a 24-hour clock.
pub fn written(ms: u64) -> (String, String) {
    let at = i64::try_from(ms)
        .ok()
        .and_then(|ms| Local.timestamp_millis_opt(ms).single())
        .unwrap_or_default();
    (
        at.format("%Y-%m-%d").to_string(),
        at.format("%H:%M").to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_read_on_either_clock() {
        let at = |hour, minute| NaiveTime::from_hms_opt(hour, minute, 0);
        assert_eq!(clock("20:30"), at(20, 30));
        assert_eq!(clock("8:30 pm"), at(20, 30));
        assert_eq!(clock("12 AM"), at(0, 0));
        assert_eq!(clock("12pm"), at(12, 0));
        assert_eq!(clock("20"), at(20, 0));
        for wrong in ["", "25:00", "13 PM", "0 am", "8:75", "soon"] {
            assert_eq!(clock(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn what_is_written_reads_back() {
        let (day, time) = written(1_800_000_000_000);
        assert_eq!(typed(&day, &time), Some(1_800_000_000_000));
        assert_eq!(typed("31/01/2027", "20:00"), None);
    }
}
