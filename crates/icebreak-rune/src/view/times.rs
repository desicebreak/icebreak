//! The times messages show: when each was sent, on the clock Settings chose
//! (Auto, 12-hour or 24-hour, with or without seconds), as the core words
//! them for the day.

use icebreak_core::chat::ChatMessage;

use crate::window::Window;

impl Window {
    /// Whether times show on a 12-hour clock: Settings' choice, or the
    /// system's while it's Auto.
    pub(crate) fn twelve_hour(&self) -> bool {
        self.prefs
            .get::<bool>("twelve_hour_clock")
            .unwrap_or_else(crate::system_clock::twelve_hour)
    }

    /// When `message` was sent, as its author line says it: the core's own
    /// words for one without a time.
    pub(crate) fn sent_time(&self, message: &ChatMessage) -> String {
        if message.timestamp == 0 {
            return message.time.clone();
        }
        icebreak_core::clock::sent(
            message.timestamp,
            icebreak_core::clock::now_ms() / 1000,
            self.twelve_hour(),
            self.prefs.flag("clock_seconds", false),
        )
    }
}

/// The wake for the next local midnight.
const DAY: rune::WakeKey = rune::WakeKey::new(0x6461_795f_7475_726e);

/// The day the message times were last worked out for, while a timeline
/// shows: the one timer to the next midnight is armed for it.
#[derive(Default)]
pub struct Day {
    armed: Option<chrono::NaiveDate>,
}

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

impl Window {
    /// Arms ONE timer to the next midnight while a timeline shows, and says
    /// true on the frame the day has turned, when "Yesterday at" and the
    /// dates move on. A time reads the minute only through its day, so
    /// nothing checks per frame or per minute.
    pub(crate) fn sync_day(&mut self, tx: &mut rune::Tx) -> bool {
        let shown = !self.client.state().messages.is_empty();
        let today = chrono::Local::now().date_naive();
        let armed = self.areas.messages.day.armed;
        if !shown {
            if armed.is_some() {
                tx.cancel_wake(DAY);
                self.areas.messages.day.armed = None;
            }
            return false;
        }
        if armed == Some(today) {
            return false;
        }
        self.areas.messages.day.armed = Some(today);
        tx.wake_after_key(DAY, to_next_midnight());
        armed.is_some()
    }
}

#[cfg(test)]
impl Day {
    pub(crate) fn armed(&self) -> Option<chrono::NaiveDate> {
        self.armed
    }

    pub(crate) fn set_armed(&mut self, day: Option<chrono::NaiveDate>) {
        self.armed = day;
    }
}
