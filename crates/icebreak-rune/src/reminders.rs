//! For Later's reminders: one timer for the nearest due, which tells of each
//! once while Icebreak runs, or when it next starts for one due while it was
//! closed. Those already due the first time Icebreak lists any are only noted
//! as told: Discord keeps a reminder until it's removed, so there may be years
//! of them.

use std::sync::Arc;

use icebreak_app_state::{Action, SavedAction};
use icebreak_model::chat::SavedMessage;
use rune::{Tx, WakeKey};

use crate::window::Window;

const WAKE: WakeKey = WakeKey::new(0x7265_6d69_6e64);

/// The setting that keeps the reminders told of, over restarts.
const TOLD: &str = "reminded";

/// The most of them kept, the oldest going first.
const KEPT: usize = 500;

/// A reminder told of: its message and when it was due, so one set anew
/// tells again.
fn key(item: &str, due_ms: u64) -> String {
    format!("{item}@{due_ms}")
}

/// The items of the reminders due at `now_ms` and not `told` of, and when
/// the next one is due.
fn split<'a>(
    list: &'a [SavedMessage],
    told: &[String],
    now_ms: u64,
) -> (Vec<(&'a str, u64)>, Option<u64>) {
    let mut due = Vec::new();
    let mut next: Option<u64> = None;
    for saved in list {
        let Some(at) = saved.due_ms else {
            continue;
        };
        if at > now_ms {
            next = Some(next.map_or(at, |next| next.min(at)));
        } else if !told.contains(&key(&saved.item, at)) {
            due.push((saved.item.as_str(), at));
        }
    }
    (due, next)
}

pub(crate) trait WindowReminders {
    /// Tells of the reminders now due and sets the timer for the next. True
    /// when a reminder came due, which what's on screen shows.
    fn sync_reminders(&mut self, now: f64, tx: &mut Tx) -> bool;
}

impl WindowReminders for Window {
    fn sync_reminders(&mut self, now: f64, tx: &mut Tx) -> bool {
        let saved = &self.client.state().saved;
        if !saved.loaded {
            return false;
        }
        let now_ms = icebreak_text::clock::now_ms();
        let same = std::ptr::eq(self.reminders.list.as_ptr(), Arc::as_ptr(&saved.list));
        let fired = self.reminders.next.is_some_and(|next| next <= now_ms);
        if same && !fired {
            return false;
        }
        let list = saved.list.clone();
        let kept: Option<Vec<String>> = self.prefs.get(TOLD);
        let first = kept.is_none();
        let mut told = kept.unwrap_or_default();
        let (due, next) = split(&list, &told, now_ms);
        self.reminders.next = next;
        match next {
            Some(next) => tx.wake_at_key(WAKE, now + (next - now_ms) as f64 / 1000.0),
            None => tx.cancel_wake(WAKE),
        }
        for &(item, at) in &due {
            told.push(key(item, at));
            if !first {
                self.client
                    .dispatch(Action::Saved(SavedAction::Remind(item.to_owned())));
            }
        }
        if first || !due.is_empty() {
            told.drain(..told.len().saturating_sub(KEPT));
            self.prefs.put(TOLD, &told);
        }
        self.reminders.list = Arc::downgrade(&list);
        fired
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_due_reminder_is_told_once_and_the_nearest_next_is_waited_for() {
        let saved = |item: &str, due_ms| SavedMessage {
            room: String::new(),
            item: item.into(),
            saved_ms: 0,
            due_ms,
            message: None,
        };
        let list = [
            saved("d:1", Some(50)),
            saved("d:2", None),
            saved("d:3", Some(300)),
            saved("d:4", Some(200)),
            saved("d:5", Some(100)),
        ];
        let told = [key("d:1", 50), key("d:5", 90)];
        assert_eq!(split(&list, &told, 100), (vec![("d:5", 100)], Some(200)));
        assert_eq!(split(&list[..2], &told, 100), (vec![], None));
    }
}
