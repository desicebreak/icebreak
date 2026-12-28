//! `layout.toml`'s keys that only Settings reads, by name: read where a
//! page draws them and written as their control changes, so they need no
//! field of their own. The same keys and values as the iced window's.

use serde::{Serialize, de::DeserializeOwned};
use toml::{Table, Value};

use super::Prefs;

/// Hottest per-row settings cached as plain struct fields on [`Prefs`] so
/// timeline, code, and sidebar rendering avoid `BTreeMap` lookups and serde.
#[derive(Clone, Copy, Debug)]
pub(super) struct Cached {
    pub twelve_hour_clock: Option<bool>,
    pub clock_seconds: bool,
    pub extra_formatting: bool,
    pub code_line_numbers: bool,
    pub collapse_long: bool,
    pub decorations: bool,
    pub server_tags: bool,
    pub nameplates: bool,
    pub display_compact_avatars: bool,
    pub name_styles: bool,
    pub peek_channels: bool,
    pub dm_search_switcher: bool,
    pub hide_voice_hint: bool,
    pub dock_people: bool,
    pub boost_gems: bool,
    pub discord_bar: Option<bool>,
    pub emoji_skin_tone: u8,
    pub group_spacing: Option<u8>,
}

impl Cached {
    pub(super) fn read(raw: &Table) -> Self {
        let flag =
            |key: &str, default: bool| raw.get(key).and_then(Value::as_bool).unwrap_or(default);
        Self {
            twelve_hour_clock: raw.get("twelve_hour_clock").and_then(Value::as_bool),
            clock_seconds: flag("clock_seconds", false),
            extra_formatting: flag("extra_formatting", true),
            code_line_numbers: flag("code_line_numbers", false),
            collapse_long: flag("collapse_long", false),
            decorations: flag("decorations", true),
            server_tags: flag("server_tags", true),
            nameplates: flag("nameplates", true),
            display_compact_avatars: flag("display_compact_avatars", false),
            name_styles: flag("name_styles", true),
            peek_channels: flag("peek_channels", false),
            dm_search_switcher: flag("dm_search_switcher", true),
            hide_voice_hint: flag("hide_voice_hint", false),
            dock_people: flag("dock_people", false),
            boost_gems: flag("boost_gems", true),
            discord_bar: raw.get("discord_bar").and_then(Value::as_bool),
            emoji_skin_tone: raw
                .get("emoji_skin_tone")
                .and_then(Value::as_integer)
                .and_then(|v| u8::try_from(v).ok())
                .unwrap_or_default(),
            group_spacing: raw
                .get("message_group_spacing")
                .and_then(Value::as_integer)
                .and_then(|v| u8::try_from(v).ok())
                .filter(|spacing| super::applied::GROUP_SPACINGS.contains(spacing)),
        }
    }
}

impl Prefs {
    /// The switch `key`, or `default` when it was never set.
    pub fn flag(&self, key: &str, default: bool) -> bool {
        self.raw
            .get(key)
            .and_then(Value::as_bool)
            .unwrap_or(default)
    }

    pub(super) fn raw_bool(&self, key: &str) -> Option<bool> {
        self.raw.get(key).and_then(Value::as_bool)
    }

    pub(super) fn raw_int(&self, key: &str) -> Option<i64> {
        self.raw.get(key).and_then(Value::as_integer)
    }

    pub(super) fn raw_str(&self, key: &str) -> Option<&str> {
        self.raw.get(key).and_then(Value::as_str)
    }

    pub fn twelve_hour_clock(&self) -> Option<bool> {
        self.cached.twelve_hour_clock
    }

    pub fn clock_seconds(&self) -> bool {
        self.cached.clock_seconds
    }

    pub fn extra_formatting(&self) -> bool {
        self.cached.extra_formatting
    }

    pub fn code_line_numbers(&self) -> bool {
        self.cached.code_line_numbers
    }

    pub fn collapse_long(&self) -> bool {
        self.cached.collapse_long
    }

    pub fn decorations(&self) -> bool {
        self.cached.decorations
    }

    #[cfg(feature = "plugins")]
    pub fn set_input_volume(&mut self, volume: u8) {
        self.set_value("microphone_volume", &volume.min(200));
    }

    #[cfg(feature = "plugins")]
    pub fn set_output_volume(&mut self, volume: u8) {
        self.set_value("speaker_volume", &volume.min(200));
    }

    pub fn card_connections(&self) -> bool {
        self.flag("card_connections", false)
    }

    pub fn server_tags(&self) -> bool {
        self.cached.server_tags
    }

    pub fn nameplates(&self) -> bool {
        self.cached.nameplates
    }

    pub fn display_compact_avatars(&self) -> bool {
        self.cached.display_compact_avatars
    }

    pub fn name_styles(&self) -> bool {
        self.cached.name_styles
    }

    pub fn peek_channels(&self) -> bool {
        self.cached.peek_channels
    }

    pub fn dm_search_switcher(&self) -> bool {
        self.cached.dm_search_switcher
    }

    pub fn hide_voice_hint(&self) -> bool {
        self.cached.hide_voice_hint
    }

    pub fn dock_people(&self) -> bool {
        self.cached.dock_people
    }

    pub fn boost_gems(&self) -> bool {
        self.cached.boost_gems
    }

    pub fn discord_bar(&self) -> Option<bool> {
        self.cached.discord_bar
    }

    pub fn emoji_skin_tone(&self) -> u8 {
        self.cached.emoji_skin_tone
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

    /// `key` as a drag has it: shown at once, and written by the
    /// [`Self::put`] that ends the drag.
    pub fn hold(&mut self, key: &str, value: &impl Serialize) {
        if let Ok(value) = Value::try_from(value) {
            self.raw.insert(key.into(), value);
            self.revision += 1;
        }
    }

    /// Takes `key` out, back to its default.
    pub fn unset(&mut self, key: &str) {
        if self.raw.remove(key).is_some() {
            self.save();
        }
    }
}
