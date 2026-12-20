//! Theme options: what the applied package lets its person switch, choose
//! or slide (`theme.toml`'s `options`). Each is kept as `theme_options` in
//! `layout.toml`, per theme, only where it isn't the default; the colours
//! it changes are drawn again at once.

use std::collections::BTreeMap;

use icebreak_themes::themes::options::{Choices, Kind as Option_, ThemeOption};
use rune::El;
use serde_json::{Number, Value};

use super::{Shelf, chosen_id, colours};
use crate::areas::settings::settings::form;
use icebreak_rune_kit::{look::Look, window::Window};

/// The options of the applied installed package that show, as rows.
pub(super) fn rows(w: &Window) -> Vec<El> {
    let id = chosen_id(w);
    let Some(package) = w.areas.themes.shelf.installed.iter().find(|p| p.id == id) else {
        return Vec::new();
    };
    let choices = choices_of(w, id);
    package
        .options
        .iter()
        .filter(|option| option.active(&package.options, &choices))
        .map(|option| one(w, id, option, &choices))
        .collect()
}

fn choices_of(w: &Window, id: &str) -> Choices {
    let all: BTreeMap<String, Choices> = w.prefs.get("theme_options").unwrap_or_default();
    all.get(id).cloned().unwrap_or_default()
}

fn number(value: f64) -> Value {
    Number::from_f64(value).map_or(Value::Null, Value::Number)
}

/// One option: its label and hint, and a switch, a pick of choices or a
/// stepped number.
fn one(w: &Window, theme: &str, option: &ThemeOption, choices: &Choices) -> El {
    let value = option.value(choices);
    let key = format!("settings/theme-option/{}", option.id);
    let (theme, id) = (theme.to_owned(), option.id.clone());
    let set = move |w: &mut Window, value: Value| change(w, &theme, &id, value);
    let end = match &option.kind {
        Option_::Toggle { .. } => {
            let on = value.as_bool().unwrap_or(false);
            return form::line_row(
                w,
                &key,
                &option.label,
                &option.description,
                Some(form::pill(w, on)),
            )
            .role("button")
            .label(option.label.as_str())
            .focusable(true)
            .hover(w.look.hover)
            .on_press(move |w: &mut Window| set(w, Value::Bool(!on)));
        }
        Option_::Choice { choices: list, .. } => {
            let current = value
                .as_str()
                .and_then(|value| list.iter().position(|choice| choice.value == value));
            let labels: Vec<&str> = list.iter().map(|choice| choice.label.as_str()).collect();
            let values: Vec<String> = list.iter().map(|choice| choice.value.clone()).collect();
            form::choice(w, &key, &labels, current, move |w, at| {
                set(w, Value::String(values[at].clone()));
            })
        }
        Option_::Slider { min, max, step, .. } => {
            stepped(w, &key, option, &value, *min, *max, *step, set)
        }
        Option_::Hue { .. } => stepped(w, &key, option, &value, 0.0, 360.0, 5.0, set),
    };
    form::line_row(w, &key, &option.label, &option.description, Some(end))
}

/// A number with − and + beside it, by `step` between `min` and `max`.
#[allow(clippy::too_many_arguments, reason = "one number's whole range")]
fn stepped(
    w: &Window,
    key: &str,
    option: &ThemeOption,
    value: &Value,
    min: f64,
    max: f64,
    step: f64,
    set: impl Fn(&mut Window, Value) + Clone + 'static,
) -> El {
    let now = value.as_f64().unwrap_or(min);
    let (down, up) = (set.clone(), set);
    let to = move |by: f64| number((now + by).clamp(min, max));
    form::stepper(
        w,
        key,
        option.describe(value),
        move |w| down(w, to(-step)),
        move |w| up(w, to(step)),
    )
}

/// Keeps `value` for option `id` of theme `theme` (nothing, where it's the
/// default), and draws the theme again from its colours.
fn change(w: &mut Window, theme: &str, id: &str, value: Value) {
    let Some(option) = w
        .areas
        .themes
        .shelf
        .installed
        .iter()
        .find(|package| package.id == theme)
        .and_then(|package| package.options.iter().find(|option| option.id == id))
    else {
        return;
    };
    let default = option.value(&Choices::default());
    let mut all: BTreeMap<String, Choices> = w.prefs.get("theme_options").unwrap_or_default();
    let mine = all.entry(theme.to_owned()).or_default();
    if value == default {
        mine.remove(id);
    } else {
        mine.insert(id.to_owned(), value);
    }
    if mine.is_empty() {
        all.remove(theme);
    }
    w.prefs.put("theme_options", &all);
    Shelf::load(w);
    let shelf = &w.areas.themes.shelf;
    if let Some(shown) = colours(theme, &shelf.custom, &shelf.installed) {
        w.look = Look::of(&shown);
    }
}
