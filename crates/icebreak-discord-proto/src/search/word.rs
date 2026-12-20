use super::*;

/// One of `words` at the start of `text`, perhaps after a `-` that
/// negates it: the longest that starts it in any case, which then has to
/// be written as the box lists it.
pub(super) fn word(
    text: &str,
    name: &'static str,
    words: &[(&str, &str)],
) -> Option<(usize, Answer)> {
    let negated = text.starts_with('-');
    let rest = &text[usize::from(negated)..];
    let (typed, api) = words
        .iter()
        .filter(|(typed, _)| starts_with_any_case(rest, typed))
        .max_by_key(|(typed, _)| typed.len())?;
    if !rest.starts_with(typed) {
        return None;
    }
    let value = if negated {
        format!("-{api}")
    } else {
        (*api).to_owned()
    };
    Some((
        usize::from(negated) + typed.len(),
        Answer::Value(name, value),
    ))
}

/// A person's answer at the start of `text`: an id, `@me`, `name#1234` or
/// a username, tried in that order.
pub(super) fn who(text: &str) -> Option<(usize, Who)> {
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    if digits >= 17 {
        let id = &text[..digits.min(20)];
        // An id has 17 to 19 digits; twenty are nobody's.
        return is_snowflake(id).then(|| (id.len(), Who::Id(id.to_owned())));
    }
    if starts_with_any_case(text, "@me") {
        return Some((3, Who::Me));
    }
    let name = text.find(['@', '#', ':']).map_or(text, |end| &text[..end]);
    let tag = text[name.len()..]
        .strip_prefix('#')
        .and_then(|rest| rest.get(..4))
        .filter(|digits| digits.bytes().all(|byte| byte.is_ascii_digit()));
    if let (false, Some(digits)) = (name.is_empty(), tag) {
        return Some((name.len() + 5, Who::Tag(name.to_owned(), digits.to_owned())));
    }
    let username = text
        .bytes()
        .take(32)
        .take_while(|byte| byte.is_ascii_alphanumeric() || *byte == b'_' || *byte == b'.')
        .count();
    (username >= 2).then(|| (username, Who::Username(text[..username].to_owned())))
}

/// An `in:` answer at the start of `text`: an optional `#`, then a quoted
/// name, backslashes escaping a quote or a backslash, or a run of anything
/// but spaces. Its length, and the name as typed, quotes and all.
pub(super) fn channel(text: &str) -> Option<(usize, &str)> {
    let value = |at: usize| -> Option<usize> {
        let rest = &text[at..];
        if let Some(quoted) = rest.strip_prefix('"') {
            let mut chars = quoted.char_indices();
            while let Some((index, character)) = chars.next() {
                match character {
                    '"' => return Some(index + 2),
                    '\\' => match chars.next() {
                        Some((_, '"' | '\\')) => {}
                        _ => break,
                    },
                    _ => {}
                }
            }
        }
        let length = rest.find(char::is_whitespace).unwrap_or(rest.len());
        (length > 0).then_some(length)
    };
    if text.starts_with('#')
        && let Some(length) = value(1)
    {
        return Some((1 + length, &text[1..=length]));
    }
    value(0).map(|length| (length, &text[..length]))
}

/// A quoted name's backslashes taken out, each keeping what follows it.
pub(super) fn unescape(text: &str) -> String {
    let mut name = String::new();
    let mut chars = text.chars();
    while let Some(character) = chars.next() {
        match character {
            '\\' => name.extend(chars.next()),
            character => name.push(character),
        }
    }
    name
}

/// Whether `text` is an id as the client tells one: 17 to 19 digits.
pub(super) fn is_snowflake(text: &str) -> bool {
    (17..=19).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// How much of `text` a date answer takes: `2026-10-13`, `2026-10`, four
/// digits, or a run of anything but digits and spaces.
pub(super) fn date_length(text: &str) -> Option<usize> {
    let digits = |from: usize, most: usize| {
        text[from..]
            .bytes()
            .take(most)
            .take_while(u8::is_ascii_digit)
            .count()
    };
    if digits(0, 4) == 4 {
        let month = text[4..].strip_prefix('-').map(|_| digits(5, 2));
        return Some(match month {
            Some(month @ 1..) => {
                let at = 5 + month;
                match text[at..].strip_prefix('-').map(|_| digits(at + 1, 2)) {
                    Some(day @ 1..) => at + 1 + day,
                    _ => at,
                }
            }
            _ => 4,
        });
    }
    let length = text
        .find(|character: char| character.is_ascii_digit() || character.is_whitespace())
        .unwrap_or(text.len());
    (length > 0).then_some(length)
}

pub(super) const MONTHS: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];

pub(super) const WEEKDAYS: [&str; 7] = [
    "sunday",
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
];

/// The snowflakes at the start of the period `word` names and of the next,
/// as the client's dates go: today, yesterday, this week (from Sunday),
/// month or year; a month or weekday of this year or week; a year since
/// Discord began; or a day as `2026-10-13`, `2026-10` being its first.
pub(super) fn period<Tz: TimeZone>(word: &str, now: &DateTime<Tz>) -> Option<(u64, u64)> {
    let today = now.date_naive();
    let week = today - Days::new(u64::from(today.weekday().num_days_from_sunday()));
    let month = today.with_day(1)?;
    let year = month.with_month(1)?;
    let day = |date: NaiveDate| Some((date, date.succ_opt()?));
    let (start, end) = match word {
        "today" => day(today)?,
        "yesterday" => day(today.pred_opt()?)?,
        "week" => (week, week + Days::new(7)),
        "month" => (month, month.checked_add_months(Months::new(1))?),
        "year" => (year, year.checked_add_months(Months::new(12))?),
        word => {
            if let Some(index) = MONTHS.iter().position(|name| *name == word) {
                let start = year.with_month(u32::try_from(index).ok()? + 1)?;
                (start, start.checked_add_months(Months::new(1))?)
            } else if let Some(index) = WEEKDAYS.iter().position(|name| *name == word) {
                day(week + Days::new(u64::try_from(index).ok()?))?
            } else if let Some(year) = word
                .parse::<i32>()
                .ok()
                .filter(|year| word.len() == 4 && (2015..=today.year()).contains(year))
            {
                let start = NaiveDate::from_ymd_opt(year, 1, 1)?;
                (start, NaiveDate::from_ymd_opt(year + 1, 1, 1)?)
            } else {
                day(calendar_day(word)?)?
            }
        }
    };
    let instant = |date: NaiveDate| {
        let midnight = now
            .timezone()
            .from_local_datetime(&date.and_hms_opt(0, 0, 0)?)
            .earliest()?;
        u64::try_from(midnight.timestamp_millis()).ok()
    };
    Some((snowflake(instant(start)?), snowflake(instant(end)?)))
}

/// A day written as `2026-10-13`, or a month or a year, which is its first
/// day, as the client's day format reads it.
pub(super) fn calendar_day(word: &str) -> Option<NaiveDate> {
    let mut parts = word.split('-');
    let year = parts.next()?.parse().ok()?;
    let mut number = || parts.next().map_or(Some(1), |part| part.parse().ok());
    let (month, day) = (number()?, number()?);
    NaiveDate::from_ymd_opt(year, month, day)
}

/// The smallest snowflake made at a Unix time in milliseconds.
pub fn snowflake(ms: u64) -> u64 {
    ms.saturating_sub(DISCORD_EPOCH) << 22
}
