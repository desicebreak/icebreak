//! `layout.json`'s keys that only Settings reads, by name: read where a
//! page draws them and written as their control changes, so they need no
//! field of their own. The same keys and values as the iced window's.

use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

use super::Prefs;

impl Prefs {
    /// The switch `key`, or `default` when it was never set.
    pub fn flag(&self, key: &str, default: bool) -> bool {
        self.raw
            .get(key)
            .and_then(Value::as_bool)
            .unwrap_or(default)
    }

    /// Turns the switch `key` over; its new value.
    pub fn toggle(&mut self, key: &str, default: bool) -> bool {
        let next = !self.flag(key, default);
        self.set_bool(key, next);
        next
    }

    /// `key`'s value, if it reads as a `T`.
    pub fn get<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        super::parsed(&self.raw, key)
    }

    /// Keeps `value` under `key`.
    pub fn put(&mut self, key: &str, value: &impl Serialize) {
        self.set_value(key, value);
    }

    /// Takes `key` out, back to its default.
    pub fn unset(&mut self, key: &str) {
        if self.raw.remove(key).is_some() {
            self.save();
        }
    }
}
