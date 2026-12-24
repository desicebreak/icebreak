//! The times messages show: when each was sent, on the clock Settings chose
//! (Auto, 12-hour or 24-hour, with or without seconds), as the core words
//! them for the day.

use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, VecDeque},
};

use chrono::{Datelike, NaiveDate};
use icebreak_model::chat::ChatMessage;
use icebreak_text::{
    clock::{self, DateFormat},
    i18n,
};

use crate::window::Window;

const TIME_CACHE_LIMIT: usize = 512;
const DAY_CACHE_CAP: usize = 128;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct TimeKey {
    seconds: u64,
    day: i32,
    twelve_hour: bool,
    with_seconds: bool,
    date_format: u8,
    lang: usize,
    format_gen: u64,
}

fn today_and_now() -> (NaiveDate, u64) {
    thread_local! {
        static LAST: Cell<(u64, NaiveDate)> = const { Cell::new((u64::MAX, NaiveDate::MIN)) };
    }
    let now_sec = clock::now_ms() / 1000;
    LAST.with(|last| {
        let (seen, today) = last.get();
        if seen == now_sec {
            return (today, now_sec);
        }
        let today = chrono::Local::now().date_naive();
        last.set((now_sec, today));
        (today, now_sec)
    })
}

#[derive(Default)]
struct DayCache {
    map: HashMap<u64, (DateFormat, i18n::Language, String)>,
    order: VecDeque<u64>,
}

/// Formats a Unix timestamp (seconds) as a localized calendar day, cached in
/// 15-minute buckets so local day boundaries stay accurate across DST and
/// quarter-hour UTC offsets without repeated `Local` conversions.
pub fn day(seconds: u64) -> String {
    if seconds == 0 {
        return String::new();
    }
    let bucket = seconds / 900;
    let format = clock::format_for(false);
    let lang = i18n::language();
    thread_local! {
        static DAYS: RefCell<DayCache> = RefCell::new(DayCache::default());
    }
    if let Some(hit) = DAYS.with(|cache| {
        cache
            .borrow()
            .map
            .get(&bucket)
            .filter(|(cached_fmt, cached_lang, _)| *cached_fmt == format && *cached_lang == lang)
            .map(|(_, _, text)| text.clone())
    }) {
        return hit;
    }
    let formatted = clock::day(seconds);
    DAYS.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(entry) = cache.map.get_mut(&bucket) {
            entry.0 = format;
            entry.1 = lang;
            entry.2.clone_from(&formatted);
            return;
        }
        while cache.order.len() >= DAY_CACHE_CAP {
            if let Some(old) = cache.order.pop_front() {
                cache.map.remove(&old);
            }
        }
        cache.order.push_back(bucket);
        cache.map.insert(bucket, (format, lang, formatted.clone()));
    });
    formatted
}

pub trait WindowTimes {
    /// Whether times show on a 12-hour clock: Settings' choice, or the
    /// system's while it's Auto.
    fn twelve_hour(&self) -> bool;
    /// When `message` was sent, as its author line says it: the core's own
    /// words for one without a time.
    fn sent_time(&self, message: &ChatMessage) -> String;
}

impl WindowTimes for Window {
    fn twelve_hour(&self) -> bool {
        self.prefs
            .twelve_hour_clock()
            .unwrap_or_else(crate::system_clock::twelve_hour)
    }

    fn sent_time(&self, message: &ChatMessage) -> String {
        if message.timestamp == 0 {
            return message.time.clone();
        }
        let twelve_hour = self.twelve_hour();
        let with_seconds = self.prefs.clock_seconds();
        let (today, now_sec) = today_and_now();
        let day = today.num_days_from_ce();
        let date_format = match clock::format_for(twelve_hour) {
            DateFormat::DayMonthYear => 0,
            DateFormat::MonthDayYear => 1,
            DateFormat::YearMonthDay => 2,
        };
        let lang = i18n::language().index();
        let key = TimeKey {
            seconds: message.timestamp,
            day,
            twelve_hour,
            with_seconds,
            date_format,
            lang,
            format_gen: icebreak_text::clock_format::generation(),
        };
        thread_local! {
            static CACHE: RefCell<HashMap<TimeKey, String>> = RefCell::new(HashMap::new());
        }
        if let Some(hit) = CACHE.with_borrow(|cache| cache.get(&key).cloned()) {
            return hit;
        }
        let formatted = clock::sent(message.timestamp, now_sec, twelve_hour, with_seconds);
        CACHE.with_borrow_mut(|cache| {
            if cache.len() >= TIME_CACHE_LIMIT {
                cache.clear();
            }
            cache.insert(key, formatted.clone());
        });
        formatted
    }
}

/// The wake for the next local midnight.
const DAY: rune::WakeKey = rune::WakeKey::new(0x6461_795f_7475_726e);

/// How long until the next local midnight, a little past it.
fn to_next_midnight() -> std::time::Duration {
    let now = chrono::Local::now();
    now.date_naive()
        .succ_opt()
        .and_then(|day| day.and_hms_opt(0, 0, 1))
        .and_then(|midnight| midnight.and_local_timezone(chrono::Local).earliest())
        .and_then(|midnight| (midnight - now).to_std().ok())
        .unwrap_or(std::time::Duration::from_secs(3600))
}

pub trait WindowTimes2 {
    /// Arms ONE timer to the next midnight while a timeline shows, and says
    /// true on the frame the day has turned, when "Yesterday at" and the
    /// dates move on. A time reads the minute only through its day, so
    /// nothing checks per frame or per minute.
    fn sync_day(&mut self, tx: &mut rune::Tx) -> bool;
}

impl WindowTimes2 for Window {
    fn sync_day(&mut self, tx: &mut rune::Tx) -> bool {
        let shown = !self.client.state().messages.is_empty();
        let armed = self.areas.messages.day.armed;
        if !shown {
            if armed.is_some() {
                tx.cancel_wake(DAY);
                self.areas.messages.day.armed = None;
            }
            return false;
        }
        let today = today_and_now().0;
        if armed == Some(today) {
            return false;
        }
        self.areas.messages.day.armed = Some(today);
        tx.wake_after_key(DAY, to_next_midnight());
        armed.is_some()
    }
}
