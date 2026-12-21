//! Theme options: switches, choices and sliders a theme offers the person,
//! each changing the theme's own fields. See `docs/themes.md`.
//!
//! An option is data like the rest of `theme.toml`: it names fields of the
//! theme by their path (`art.overlays.grain`, `layout.messages`) and the
//! values they take while it's on, chosen or slid, or a named set of such
//! changes from the theme's `sets`. Applying it rewrites the theme's JSON
//! before [`super::Package::resolve_with`] reads it, so every value an option
//! sets is checked against its range exactly as if the theme had written it.

use std::collections::BTreeMap;

use std::fmt::Write as _;

use serde_json::{Map, Value};

use super::package::Error;

mod read_options;

pub use read_options::*;

/// The person's choices for one theme, by the option's id: `true`/`false`
/// for a toggle, the choice's `value` for a choice, a number for a slider.
/// An option it doesn't name is at its default.
pub type Choices = BTreeMap<String, Value>;

/// Changes to the theme's fields, in order: each a path and the value it
/// takes, `null` taking the field away.
pub type Overrides = Vec<(String, Value)>;

/// The most options a theme offers.
pub const MAX_OPTIONS: usize = 12;

/// The most choices one choice option has.
pub const MAX_CHOICES: usize = 8;

/// The most steps a slider has.
pub const MAX_STEPS: f64 = 1000.0;

/// The id of the option a theme with ransom names offers without declaring
/// it, and that one declared under the same id replaces.
pub const RANSOM: &str = "ransom-names";

/// One option, as Settings shows it under the theme.
#[derive(Clone, Debug, PartialEq)]
pub struct ThemeOption {
    pub id: String,
    pub label: String,
    /// A sentence under the label; empty for none.
    pub description: String,
    pub kind: Kind,
    /// Another option's id and the value it has to have for this one to
    /// apply and show, such as a hue only for a "custom" preset.
    pub when: Option<(String, Value)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// A switch: `on` applies while it's on, `off` while it's off.
    Toggle {
        default: bool,
        on: Overrides,
        off: Overrides,
    },
    /// One of several, each with what it changes.
    Choice {
        default: usize,
        choices: Vec<Choice>,
    },
    /// A number between `min` and `max`, by `step`, written to every path.
    /// Icebreak's own [`SOUNDS`] has no paths: the app applies it.
    Slider {
        default: f64,
        min: f64,
        max: f64,
        step: f64,
        paths: Vec<String>,
    },
    /// A hue, 0 to 360 degrees, that colours are made from: each keeps its
    /// own lightness and chroma (OKLCH), so its contrast holds whatever the
    /// hue.
    Hue {
        default: f64,
        colours: Vec<HueColour>,
    },
}

/// One colour a hue option makes: the field it's written to, and the
/// lightness (0 to 1), chroma (0 to 0.37) and opacity it's made with.
#[derive(Clone, Debug, PartialEq)]
pub struct HueColour {
    pub path: String,
    pub lightness: f64,
    pub chroma: f64,
    pub alpha: f64,
}

/// The id of the slider Icebreak adds to a theme that ships sounds: how loud
/// they play, 0 (off) to 100%, beside Icebreak's own volumes.
pub const SOUNDS: &str = "theme-sounds";

/// The id of the choice Icebreak adds to a theme that ships both a dark and
/// a light variant: follow the system, or pin one.
pub const MODE: &str = "mode";

/// What a hue option's slider steps by while `theme check` tries it.
pub const HUE_CHECK_STEP: f64 = 30.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub value: String,
    pub label: String,
    pub set: Overrides,
}

impl ThemeOption {
    /// What the person has for it: their choice when it's one the option
    /// has, its default otherwise.
    pub fn value(&self, choices: &Choices) -> Value {
        let chosen = choices.get(&self.id);
        match &self.kind {
            Kind::Toggle { default, .. } => {
                Value::Bool(chosen.and_then(Value::as_bool).unwrap_or(*default))
            }
            Kind::Choice { default, choices } => {
                let value = chosen
                    .and_then(Value::as_str)
                    .filter(|value| choices.iter().any(|choice| choice.value == *value))
                    .unwrap_or(&choices[*default].value);
                Value::String(value.to_owned())
            }
            Kind::Slider {
                default,
                min,
                max,
                step,
                ..
            } => {
                let value = chosen.and_then(Value::as_f64).unwrap_or(*default);
                number(snap(value, *min, *max, *step))
            }
            Kind::Hue { default, .. } => {
                let value = chosen.and_then(Value::as_f64).unwrap_or(*default);
                number(snap(value, 0.0, 360.0, 1.0))
            }
        }
    }

    /// Whether it applies with `choices`: always, unless its `when` names
    /// another option's value that isn't chosen.
    pub fn active(&self, options: &[ThemeOption], choices: &Choices) -> bool {
        let Some((other, wanted)) = &self.when else {
            return true;
        };
        options
            .iter()
            .find(|option| option.id == *other)
            .is_some_and(|option| option.value(choices) == *wanted)
    }

    /// Its default, as [`Self::value`] gives it.
    pub fn default_value(&self) -> Value {
        self.value(&Choices::new())
    }

    /// What it changes at `value`.
    pub fn overrides(&self, value: &Value) -> Overrides {
        match &self.kind {
            Kind::Toggle { default, on, off } => {
                if value.as_bool().unwrap_or(*default) {
                    on.clone()
                } else {
                    off.clone()
                }
            }
            Kind::Choice { default, choices } => value
                .as_str()
                .and_then(|value| choices.iter().find(|choice| choice.value == value))
                .unwrap_or(&choices[*default])
                .set
                .clone(),
            Kind::Slider { paths, .. } => paths
                .iter()
                .map(|path| (path.clone(), value.clone()))
                .collect(),
            Kind::Hue { default, colours } => {
                let hue = value.as_f64().unwrap_or(*default);
                colours
                    .iter()
                    .map(|colour| (colour.path.clone(), Value::String(colour.at(hue))))
                    .collect()
            }
        }
    }

    /// The values other than its default that `theme check` tries it at:
    /// a toggle flipped, every other choice, a slider's two ends.
    pub fn alternatives(&self) -> Vec<Value> {
        let default = self.default_value();
        let mut values = match &self.kind {
            Kind::Toggle { default, .. } => vec![Value::Bool(!default)],
            Kind::Choice { choices, .. } => choices
                .iter()
                .map(|choice| Value::String(choice.value.clone()))
                .collect(),
            Kind::Slider { min, max, .. } => vec![number(*min), number(*max)],
            Kind::Hue { .. } => (0..12)
                .map(|step| number(f64::from(step) * HUE_CHECK_STEP))
                .collect(),
        };
        values.retain(|value| *value != default);
        values.dedup();
        values
    }

    /// `value` as Settings words it: `on`, the choice's label, the number.
    pub fn describe(&self, value: &Value) -> String {
        match &self.kind {
            Kind::Toggle { .. } => {
                if value.as_bool().unwrap_or(false) {
                    "on".into()
                } else {
                    "off".into()
                }
            }
            Kind::Choice { choices, .. } => value
                .as_str()
                .and_then(|value| choices.iter().find(|choice| choice.value == value))
                .map_or_else(|| value.to_string(), |choice| choice.label.clone()),
            // `100`, not `100.0`; `0.5` as it is.
            Kind::Slider { .. } => match value.as_f64() {
                Some(number) if number.fract() == 0.0 && number.abs() < 1e15 => {
                    format!("{}", number as i64)
                }
                Some(number) => format!("{}", (number * 100.0).round() / 100.0),
                None => value.to_string(),
            },
            Kind::Hue { .. } => format!("{}°", value.as_f64().unwrap_or(0.0).round()),
        }
    }
}

impl HueColour {
    /// The colour at `hue` degrees, as `#rrggbb` or `#rrggbbaa`.
    pub fn at(&self, hue: f64) -> String {
        let [r, g, b] = oklch(self.lightness, self.chroma, hue);
        let alpha = (self.alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
        if alpha == 255 {
            format!("#{r:02x}{g:02x}{b:02x}")
        } else {
            format!("#{r:02x}{g:02x}{b:02x}{alpha:02x}")
        }
    }
}

/// OKLCH to sRGB, 8 bits a channel. A colour outside sRGB keeps its
/// lightness and hue and loses chroma until it fits, so a hue never makes
/// text lighter or darker than the theme said.
pub fn oklch(lightness: f64, chroma: f64, hue: f64) -> [u8; 3] {
    fn linear(lightness: f64, chroma: f64, hue: f64) -> [f64; 3] {
        let (a, b) = (
            chroma * hue.to_radians().cos(),
            chroma * hue.to_radians().sin(),
        );
        let l = (lightness + 0.396_337_777_4 * a + 0.215_803_757_3 * b).powi(3);
        let m = (lightness - 0.105_561_345_8 * a - 0.063_854_172_8 * b).powi(3);
        let s = (lightness - 0.089_484_177_5 * a - 1.291_485_548 * b).powi(3);
        [
            4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s,
            -1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s,
            -0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701 * s,
        ]
    }
    let fits = |rgb: [f64; 3]| rgb.iter().all(|channel| (-1e-4..=1.0001).contains(channel));
    let lightness = lightness.clamp(0.0, 1.0);
    let mut rgb = linear(lightness, chroma, hue);
    if !fits(rgb) {
        let (mut low, mut high) = (0.0, chroma);
        for _ in 0..24 {
            let middle = (low + high) / 2.0;
            if fits(linear(lightness, middle, hue)) {
                low = middle;
            } else {
                high = middle;
            }
        }
        rgb = linear(lightness, low, hue);
    }
    rgb.map(|channel| {
        let channel = channel.clamp(0.0, 1.0);
        let encoded = if channel <= 0.003_130_8 {
            12.92 * channel
        } else {
            1.055 * channel.powf(1.0 / 2.4) - 0.055
        };
        (encoded * 255.0).round() as u8
    })
}

/// The slider Icebreak adds to a theme with sounds; see [`SOUNDS`].
pub fn sounds_option() -> ThemeOption {
    ThemeOption {
        id: SOUNDS.to_owned(),
        label: "Theme sounds".to_owned(),
        description: "How loud the theme's own sounds play; all the way down is off. Icebreak's own sounds keep their volume."
            .to_owned(),
        kind: Kind::Slider {
            default: 100.0,
            min: 0.0,
            max: 100.0,
            step: 5.0,
            paths: Vec::new(),
        },
        when: None,
    }
}

/// The choice Icebreak adds to a theme with both variants; see [`MODE`].
pub fn mode_option() -> ThemeOption {
    let choice = |value: &str, label: &str| Choice {
        value: value.to_owned(),
        label: label.to_owned(),
        set: Vec::new(),
    };
    ThemeOption {
        id: MODE.to_owned(),
        label: "Light or dark".to_owned(),
        description: "Auto follows your system's light or dark windows.".to_owned(),
        kind: Kind::Choice {
            default: 0,
            choices: vec![
                choice("auto", "Auto"),
                choice("dark", "Dark"),
                choice("light", "Light"),
            ],
        },
        when: None,
    }
}

/// The option a theme with ransom names offers unless it declares its own
/// under [`RANSOM`]: on, names are cut into the theme's letters; off, they
/// show plainly.
pub fn ransom_option() -> ThemeOption {
    ThemeOption {
        id: RANSOM.to_owned(),
        label: "Ransom names".to_owned(),
        description: "People's names cut from the theme's letters. Off, they show as plain text."
            .to_owned(),
        kind: Kind::Toggle {
            default: true,
            on: Vec::new(),
            off: vec![("type.names.style".to_owned(), Value::Null)],
        },
        when: None,
    }
}

/// Every change `choices` makes, option by option in the theme's order.
pub fn overrides(options: &[ThemeOption], choices: &Choices) -> Overrides {
    options
        .iter()
        .filter(|option| option.active(options, choices))
        .flat_map(|option| option.overrides(&option.value(choices)))
        .collect()
}

/// The sets of choices `theme check` tries: the defaults, then each option
/// moved to each of its alternatives with the others at their defaults,
/// each with a phrase naming it.
pub fn combinations(options: &[ThemeOption]) -> Vec<(String, Choices)> {
    let mut combinations = vec![(String::new(), Choices::new())];
    for option in options {
        // An option that changes no field (Icebreak's own) has nothing to try.
        if option.overrides(&option.default_value()).is_empty()
            && option
                .alternatives()
                .iter()
                .all(|value| option.overrides(value).is_empty())
        {
            continue;
        }
        let mut values = option.alternatives();
        if option.when.is_some() {
            // Tried where it applies, its default too.
            values.insert(0, option.default_value());
        }
        for value in values {
            let mut phrase = format!("with \"{}\" {}", option.label, option.describe(&value));
            let mut choices = Choices::new();
            if let Some((other, wanted)) = &option.when {
                if let Some(other) = options.iter().find(|known| known.id == *other) {
                    let _ = write!(
                        phrase,
                        " and \"{}\" {}",
                        other.label,
                        other.describe(wanted)
                    );
                }
                choices.insert(other.clone(), wanted.clone());
            }
            choices.insert(option.id.clone(), value);
            combinations.push((phrase, choices));
        }
    }
    combinations
}

fn number(value: f64) -> Value {
    serde_json::Number::from_f64(value).map_or(Value::Null, Value::Number)
}

/// `value` on the slider's steps, within its ends.
pub fn snap(value: f64, min: f64, max: f64, step: f64) -> f64 {
    let steps = ((value.clamp(min, max) - min) / step).round();
    // Rounded to a millionth, so 0.1 steps don't show as 0.30000000000000004.
    (((min + steps * step).min(max)) * 1e6).round() / 1e6
}

#[cfg(test)]
mod tests;
