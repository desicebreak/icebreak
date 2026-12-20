//! A plugin's own settings: the `settings` array of its manifest, checked
//! into a [`Schema`], the values a person chose, kept in
//! `<data>/plugins/data/<id>/settings.toml` by a [`Store`], and the form
//! Settings → Plugins draws from them ([`Form`]).
//!
//! A schema is strict: a field a setting doesn't take, a type Icebreak
//! doesn't know, a default its own rules refuse or a cap passed refuses the
//! whole manifest, so a mistake fails loudly where the plugin's author sees
//! it. Values are forgiving: a stored value the schema refuses is dropped and
//! logged, and its default takes its place. See `docs/plugins/settings.md`.

use std::{
    collections::BTreeMap,
    io::Write,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

use serde::Deserialize;

use serde_json::Value as Json;

use icebreak_plugins_store::pending::{self, hold};

use super::ui;

pub use icebreak_plugins_store::pending::pending;

mod check_key;
mod kind;
mod schema;
mod store;

use check_key::*;
pub use kind::*;
pub use schema::*;
pub use store::*;

/// The most settings one plugin declares.
pub const SETTINGS: usize = 64;

/// The most bytes in a setting's or a field's key.
pub const KEY_BYTES: usize = 64;

/// The most characters in a description.
pub const DESCRIPTION_CHARS: usize = 256;

/// The most characters a string setting can hold, and its cap when the
/// manifest names none.
pub const TEXT_CHARS: usize = 4096;

pub const DEFAULT_TEXT_CHARS: usize = 256;

/// The most options in a select. Its open list scrolls, so this isn't how many
/// fit: it keeps one setting's list to rows the page builds within a frame
/// while it is open, and a manifest's settings to a size read at once. A list
/// of every sound Discord has (about 100) fits.
pub const OPTIONS: usize = 256;

/// The most fields in a list's record.
pub const FIELDS: usize = 8;

/// The most rows a list can hold, and its cap when the manifest names none.
pub const ROWS: usize = 256;

pub const DEFAULT_ROWS: usize = 64;

/// The most bytes in a `pattern`.
pub const PATTERN_BYTES: usize = 256;

/// The most positions a slider has.
pub const SLIDER_STEPS: f64 = 1000.0;

/// The most people, channels, servers or roles one picker setting holds.
pub const PICKED: usize = 256;

/// The most bytes in one picked id.
pub const PICKED_BYTES: usize = 128;

/// The most tests in one `show` or `enable`.
pub const TESTS: usize = 8;

/// The most `settings.on_change` calls one plugin may have outstanding: a
/// plugin asks once, and a guest that asks again and again would otherwise
/// have the parent keep a list of its ids for the instance's life.
pub const MAX_WATCHERS: usize = 4;

/// The largest `settings.toml` read; a larger one is left alone and the
/// defaults apply.
pub const FILE_BYTES: u64 = 1024 * 1024;

/// What each plugin's values are kept in, in its folder under `data/`.
pub const FILE: &str = "settings.toml";

/// A plugin's settings, in the order its manifest declares them.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(try_from = "Vec<RawSetting>")]
pub struct Schema {
    pub settings: Vec<Setting>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Setting {
    pub key: String,
    pub label: String,
    pub description: String,
    pub kind: Kind,
    /// Shown only while every test holds, and the settings they name show.
    pub show: Vec<Test>,
    /// Can be changed only while every test holds, and the settings they
    /// name can be.
    pub enable: Vec<Test>,
    /// Kept, read and written by the plugin (`settings.set`), and never
    /// drawn in the form: a value a plugin's own page draws, or an old key
    /// kept while a plugin moves to a new one.
    pub hidden: bool,
}

/// What a picker setting picks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picked {
    /// Someone, by their Discord user id.
    Person,
    /// A channel, by Icebreak's room id (`discord:<server>:<channel>`).
    Channel,
    /// A server, by Icebreak's id for it (`discord:<server>`).
    Server,
    /// A role, as `<server id>:<role id>` (`discord:<server>:<role>`).
    Role,
}

impl Picked {
    pub fn name(self) -> &'static str {
        match self {
            Picked::Person => "person",
            Picked::Channel => "channel",
            Picked::Server => "server",
            Picked::Role => "role",
        }
    }
}

/// A setting's type, with its rules and default.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Bool {
        default: bool,
    },
    String(Text),
    Select {
        options: Vec<Choice>,
        default: String,
    },
    /// A number chosen on a track, from `min` to `max` in `step`s.
    Slider(Range),
    /// A number typed in, within the range given.
    Number(Range),
    /// A whole number typed in, within the range given.
    Integer {
        min: Option<i64>,
        max: Option<i64>,
        step: Option<i64>,
        default: i64,
    },
    /// Rows of records the person adds, removes and reorders.
    List {
        fields: Vec<Field>,
        max_rows: usize,
        default: Vec<Record>,
    },
    /// Drawn by the plugin as a widget tree, which the runtime supplies; it
    /// has no value here.
    Widget,
    /// A colour, as `#rrggbb` or `#rrggbbaa`; empty for none.
    Colour {
        default: String,
    },
    /// A person, a channel, a server or a role, chosen from the ones this
    /// account knows: one id (empty for none), or with `multiple` any number.
    Pick {
        what: Picked,
        multiple: bool,
        default: Value,
    },
    /// A heading over the settings after it: its label and description,
    /// and no value.
    Heading,
}

#[derive(Clone, Debug)]
pub struct Text {
    pub default: String,
    pub max_chars: usize,
    pub placeholder: String,
    /// What a typed value must match. An empty value always may be.
    pub pattern: Option<regex::Regex>,
    /// What's said when a value doesn't match.
    pub pattern_message: String,
    /// Several lines (`type: "text"`), rather than one.
    pub multiline: bool,
    /// Drawn hidden, as a password is (`secret: true`): a token or a key.
    pub secret: bool,
}

impl PartialEq for Text {
    fn eq(&self, other: &Self) -> bool {
        self.default == other.default
            && self.max_chars == other.max_chars
            && self.placeholder == other.placeholder
            && self.pattern.as_ref().map(regex::Regex::as_str)
                == other.pattern.as_ref().map(regex::Regex::as_str)
            && self.pattern_message == other.pattern_message
            && self.multiline == other.multiline
            && self.secret == other.secret
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub value: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Range {
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: Option<f64>,
    pub default: f64,
}

/// A field of a list's records: `bool`, `string`, `select`, `number` or
/// `integer`, without `when`.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub key: String,
    pub label: String,
    pub kind: Kind,
}

/// A test on another setting, declared before this one.
#[derive(Clone, Debug, PartialEq)]
pub struct Test {
    pub setting: String,
    pub check: Check,
}

/// The closed set of tests.
#[derive(Clone, Debug, PartialEq)]
pub enum Check {
    Is(Value),
    Not(Value),
    In(Vec<Value>),
    /// A string without text, or a list without rows; `false` for the
    /// opposite.
    Empty(bool),
}

/// A setting's value.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Bool(bool),
    /// A string's text, or a select's chosen option.
    Text(String),
    Number(f64),
    Integer(i64),
    List(Vec<Record>),
    /// A picker's ids, with `multiple`.
    Many(Vec<String>),
}

/// A list's row: each field's value, by key.
pub type Record = BTreeMap<String, Value>;

/// A plugin's values, by key. A widget setting has none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Values(pub BTreeMap<String, Value>);

impl Values {
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.0.get(key)
    }

    /// The values as `settings.toml` holds them, and `settings.get` gives
    /// them: an object by key, a list as an array of objects.
    pub fn to_json(&self) -> Json {
        Json::Object(
            self.0
                .iter()
                .map(|(key, value)| (key.clone(), value.to_json()))
                .collect(),
        )
    }
}

impl Value {
    pub fn to_json(&self) -> Json {
        match self {
            Value::Bool(on) => Json::Bool(*on),
            Value::Text(text) => Json::String(text.clone()),
            Value::Number(number) => serde_json::Number::from_f64(*number)
                .map(Json::Number)
                .unwrap_or(Json::Null),
            Value::Integer(number) => Json::from(*number),
            Value::List(rows) => Json::Array(
                rows.iter()
                    .map(|record| {
                        Json::Object(
                            record
                                .iter()
                                .map(|(key, value)| (key.clone(), value.to_json()))
                                .collect(),
                        )
                    })
                    .collect(),
            ),
            Value::Many(ids) => Json::Array(ids.iter().cloned().map(Json::String).collect()),
        }
    }
}

/// A number as the form writes it: `3`, `0.25`.
pub fn number_text(number: f64) -> String {
    number.to_string()
}

// The manifest's shape, before it's checked.

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSetting {
    key: String,
    #[serde(rename = "type")]
    kind: String,
    label: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    default: Option<Json>,
    #[serde(default)]
    options: Option<Vec<RawChoice>>,
    #[serde(default)]
    min: Option<f64>,
    #[serde(default)]
    max: Option<f64>,
    #[serde(default)]
    step: Option<f64>,
    #[serde(default)]
    max_length: Option<usize>,
    #[serde(default)]
    placeholder: Option<String>,
    #[serde(default)]
    pattern: Option<String>,
    #[serde(default)]
    pattern_message: Option<String>,
    #[serde(default)]
    fields: Option<Vec<RawSetting>>,
    #[serde(default)]
    max_rows: Option<usize>,
    #[serde(default)]
    when: Option<RawWhen>,
    #[serde(default)]
    multiple: Option<bool>,
    #[serde(default)]
    secret: Option<bool>,
    #[serde(default)]
    hidden: Option<bool>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawChoice {
    Value(String),
    Labelled { value: String, label: String },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawWhen {
    #[serde(default)]
    show: Option<RawTests>,
    #[serde(default)]
    enable: Option<RawTests>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawTests {
    One(RawTest),
    All(Vec<RawTest>),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTest {
    setting: String,
    #[serde(default)]
    is: Option<Json>,
    #[serde(default)]
    not: Option<Json>,
    #[serde(default, rename = "in")]
    any: Option<Vec<Json>>,
    #[serde(default)]
    empty: Option<bool>,
}

impl TryFrom<Vec<RawSetting>> for Schema {
    type Error = String;

    fn try_from(raw: Vec<RawSetting>) -> Result<Self, String> {
        if raw.len() > SETTINGS {
            return Err(format!("a plugin has at most {SETTINGS} settings"));
        }
        let mut settings: Vec<Setting> = Vec::with_capacity(raw.len());
        for raw in raw {
            let key = raw.key.clone();
            let setting =
                check_setting(raw, &settings).map_err(|why| format!("setting {key:?}: {why}"))?;
            settings.push(setting);
        }
        Ok(Self { settings })
    }
}

#[cfg(test)]
mod tests;
