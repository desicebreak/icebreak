use super::*;

impl Kind {
    pub(super) fn with_default(self, value: Value) -> Kind {
        match (self, value) {
            (Kind::Bool { .. }, Value::Bool(default)) => Kind::Bool { default },
            (Kind::String(text), Value::Text(default)) => Kind::String(Text { default, ..text }),
            (Kind::Select { options, .. }, Value::Text(default)) => {
                Kind::Select { options, default }
            }
            (Kind::Slider(range), Value::Number(default)) => {
                Kind::Slider(Range { default, ..range })
            }
            (Kind::Number(range), Value::Number(default)) => {
                Kind::Number(Range { default, ..range })
            }
            (Kind::Integer { min, max, step, .. }, Value::Integer(default)) => Kind::Integer {
                min,
                max,
                step,
                default,
            },
            (
                Kind::List {
                    fields, max_rows, ..
                },
                Value::List(default),
            ) => Kind::List {
                fields,
                max_rows,
                default,
            },
            (Kind::Colour { .. }, Value::Text(default)) => Kind::Colour { default },
            (Kind::Pick { what, multiple, .. }, default) => Kind::Pick {
                what,
                multiple,
                default,
            },
            (kind, _) => kind,
        }
    }

    /// Its default value; `None` for a widget.
    pub fn default_value(&self) -> Option<Value> {
        Some(match self {
            Kind::Bool { default } => Value::Bool(*default),
            Kind::String(text) => Value::Text(text.default.clone()),
            Kind::Select { default, .. } => Value::Text(default.clone()),
            Kind::Slider(range) | Kind::Number(range) => Value::Number(range.default),
            Kind::Integer { default, .. } => Value::Integer(*default),
            Kind::List { default, .. } => Value::List(default.clone()),
            Kind::Colour { default } => Value::Text(default.clone()),
            Kind::Pick { default, .. } => default.clone(),
            Kind::Widget | Kind::Heading => return None,
        })
    }

    /// A value from JSON, as a manifest's default or `settings.toml` holds
    /// it, refused with the reason when the setting can't hold it.
    pub fn read(&self, json: &Json) -> Result<Value, String> {
        match (self, json) {
            (Kind::Bool { .. }, Json::Bool(on)) => Ok(Value::Bool(*on)),
            (
                Kind::String(_)
                | Kind::Select { .. }
                | Kind::Colour { .. }
                | Kind::Pick {
                    multiple: false, ..
                },
                Json::String(text),
            ) => self
                .check(Value::Text(text.clone()))
                .map_err(|refused| refused.message),
            (Kind::Pick { multiple: true, .. }, Json::Array(ids)) => {
                let ids = ids
                    .iter()
                    .map(|id| id.as_str().map(str::to_owned).ok_or("an id isn't a string"))
                    .collect::<Result<Vec<_>, _>>()?;
                self.check(Value::Many(ids))
                    .map_err(|refused| refused.message)
            }
            (Kind::Slider(_) | Kind::Number(_), Json::Number(number)) => {
                let number = number.as_f64().ok_or("not a number")?;
                self.check(Value::Number(number))
                    .map_err(|refused| refused.message)
            }
            (Kind::Integer { .. }, Json::Number(number)) => {
                let number = number.as_i64().ok_or("not a whole number")?;
                self.check(Value::Integer(number))
                    .map_err(|refused| refused.message)
            }
            (
                Kind::List {
                    fields, max_rows, ..
                },
                Json::Array(rows),
            ) => {
                if rows.len() > *max_rows {
                    return Err(format!("it has over {max_rows} rows"));
                }
                rows.iter()
                    .map(|row| {
                        let Json::Object(row) = row else {
                            return Err("a row isn't an object".to_owned());
                        };
                        let (record, problems) = read_record(fields, row);
                        problems.into_iter().next().map_or(Ok(record), Err)
                    })
                    .collect::<Result<Vec<_>, _>>()
                    .map(Value::List)
            }
            (Kind::Widget, _) => Err("a widget setting holds no value".into()),
            (Kind::Heading, _) => Err("a heading holds no value".into()),
            (kind, _) => Err(format!("it isn't {}", kind.type_words())),
        }
    }

    pub(super) fn type_words(&self) -> &'static str {
        match self {
            Kind::Bool { .. } => "true or false",
            Kind::String(_) | Kind::Select { .. } => "a string",
            Kind::Slider(_) | Kind::Number(_) => "a number",
            Kind::Integer { .. } => "a whole number",
            Kind::List { .. } => "a list of rows",
            Kind::Colour { .. } => "a colour such as #5865f2",
            Kind::Pick {
                multiple: false, ..
            } => "an id",
            Kind::Pick { multiple: true, .. } => "a list of ids",
            Kind::Widget | Kind::Heading => "a value",
        }
    }

    /// Whether this setting may hold `value`, refused in plain words a form
    /// can show under the field.
    pub fn check(&self, value: Value) -> Result<Value, Refused> {
        let refuse = |message: String, value: &Value| Refused {
            message,
            input: match value {
                Value::Text(text) => text.clone(),
                Value::Number(number) => number_text(*number),
                Value::Integer(number) => number.to_string(),
                Value::Many(ids) => ids.join("\n"),
                _ => String::new(),
            },
        };
        match (self, &value) {
            (Kind::Bool { .. }, Value::Bool(_)) => Ok(value),
            (Kind::String(text), Value::Text(typed)) => {
                if typed.chars().count() > text.max_chars {
                    Err(refuse(
                        format!("Keep it to {} characters.", text.max_chars),
                        &value,
                    ))
                } else if text.multiline
                    && typed
                        .split('\n')
                        .any(|line| icebreak_plugin_api::text::check(line).is_err())
                {
                    Err(refuse("Use plain text, without tabs.".into(), &value))
                } else if !text.multiline && icebreak_plugin_api::text::check(typed).is_err() {
                    Err(refuse("Use one line, without tabs.".into(), &value))
                } else if !typed.is_empty()
                    && text
                        .pattern
                        .as_ref()
                        .is_some_and(|pattern| !pattern.is_match(typed))
                {
                    let message = if text.pattern_message.is_empty() {
                        "That isn't in the form this setting takes.".to_owned()
                    } else {
                        text.pattern_message.clone()
                    };
                    Err(refuse(message, &value))
                } else {
                    Ok(value)
                }
            }
            (Kind::Select { options, .. }, Value::Text(chosen)) => {
                if options.iter().any(|option| option.value == *chosen) {
                    Ok(value)
                } else {
                    Err(refuse("Choose one of the options.".into(), &value))
                }
            }
            (Kind::Slider(range) | Kind::Number(range), Value::Number(number)) => {
                let number = *number;
                let words = range_words(range.min, range.max, number_text);
                if !number.is_finite()
                    || range.min.is_some_and(|min| number < min)
                    || range.max.is_some_and(|max| number > max)
                {
                    Err(refuse(format!("Enter a number{words}."), &value))
                } else if let Some(step) = range.step
                    && !on_step(number - range.min.unwrap_or(0.0), step)
                {
                    Err(refuse(
                        format!("Use steps of {}.", number_text(step)),
                        &value,
                    ))
                } else {
                    Ok(value)
                }
            }
            (Kind::Integer { min, max, step, .. }, Value::Integer(number)) => {
                let number = *number;
                let words = range_words(*min, *max, |number: i64| number.to_string());
                if min.is_some_and(|min| number < min) || max.is_some_and(|max| number > max) {
                    Err(refuse(format!("Enter a whole number{words}."), &value))
                } else if let Some(step) = step
                    && (i128::from(number) - i128::from(min.unwrap_or(0))) % i128::from(*step) != 0
                {
                    Err(refuse(format!("Use steps of {step}."), &value))
                } else {
                    Ok(value)
                }
            }
            (Kind::Colour { .. }, Value::Text(code)) => {
                if code.is_empty() || colour_code(code) {
                    Ok(value)
                } else {
                    Err(refuse("Use a colour code such as #5865f2.".into(), &value))
                }
            }
            (
                Kind::Pick {
                    multiple: false, ..
                },
                Value::Text(id),
            ) => {
                if picked_id(id) || id.is_empty() {
                    Ok(value)
                } else {
                    Err(refuse("That isn't an id this can hold.".into(), &value))
                }
            }
            (Kind::Pick { multiple: true, .. }, Value::Many(ids)) => {
                if ids.len() > PICKED {
                    Err(refuse(format!("It holds up to {PICKED}."), &value))
                } else if ids.iter().all(|id| picked_id(id)) {
                    Ok(value)
                } else {
                    Err(refuse("That isn't an id this can hold.".into(), &value))
                }
            }
            (Kind::List { max_rows, .. }, Value::List(rows)) => {
                if rows.len() > *max_rows {
                    Err(refuse(format!("It holds up to {max_rows} rows."), &value))
                } else {
                    Ok(value)
                }
            }
            _ => Err(refuse(format!("Enter {}.", self.type_words()), &value)),
        }
    }

    /// What the form typed, as this setting's value: a select's option by
    /// its value, a number's text.
    pub fn parse(&self, input: Input) -> Result<Value, Refused> {
        let refuse = |message: &str, input: &str| Refused {
            message: message.to_owned(),
            input: input.to_owned(),
        };
        let value = match (self, input) {
            (Kind::Bool { .. }, Input::Bool(on)) => Value::Bool(on),
            (Kind::String(_) | Kind::Select { .. }, Input::Text(text)) => Value::Text(text),
            // A colour or an id loses the spaces round it.
            (
                Kind::Colour { .. }
                | Kind::Pick {
                    multiple: false, ..
                },
                Input::Text(text),
            ) => Value::Text(text.trim().to_owned()),
            // A picker of several takes its ids one a line, each once.
            (Kind::Pick { multiple: true, .. }, Input::Text(text)) => {
                let mut ids: Vec<String> = Vec::new();
                for id in text.lines().map(str::trim).filter(|id| !id.is_empty()) {
                    if !ids.iter().any(|known| known == id) {
                        ids.push(id.to_owned());
                    }
                }
                Value::Many(ids)
            }
            (Kind::Slider(range) | Kind::Number(range), Input::Text(text)) => {
                match text.trim().parse::<f64>() {
                    Ok(number) if number.is_finite() => Value::Number(number),
                    _ => {
                        let words = range_words(range.min, range.max, number_text);
                        return Err(refuse(&format!("Enter a number{words}."), &text));
                    }
                }
            }
            (Kind::Integer { min, max, .. }, Input::Text(text)) => match text.trim().parse::<i64>()
            {
                Ok(number) => Value::Integer(number),
                Err(_) => {
                    let words = range_words(*min, *max, |number: i64| number.to_string());
                    return Err(refuse(&format!("Enter a whole number{words}."), &text));
                }
            },
            (kind, input) => {
                let text = match input {
                    Input::Text(text) => text,
                    Input::Bool(on) => on.to_string(),
                };
                return Err(refuse(&format!("Enter {}.", kind.type_words()), &text));
            }
        };
        self.check(value)
    }
}

/// `#rgb`, `#rrggbb` or `#rrggbbaa`.
pub fn colour_code(code: &str) -> bool {
    code.strip_prefix('#').is_some_and(|hex| {
        matches!(hex.len(), 3 | 6 | 8) && hex.bytes().all(|byte| byte.is_ascii_hexdigit())
    })
}

/// An id a picker holds: Discord's digits, or Icebreak's `discord:` ids, with
/// nothing that isn't printable.
pub(super) fn picked_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= PICKED_BYTES
        && id.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b':' | b'@' | b'_' | b'-' | b'.')
        })
}

pub(super) fn range_words<T: Copy>(
    min: Option<T>,
    max: Option<T>,
    text: impl Fn(T) -> String,
) -> String {
    match (min, max) {
        (Some(min), Some(max)) => format!(" from {} to {}", text(min), text(max)),
        (Some(min), None) => format!(" of {} or more", text(min)),
        (None, Some(max)) => format!(" of {} or less", text(max)),
        (None, None) => String::new(),
    }
}

pub(super) fn on_step(offset: f64, step: f64) -> bool {
    let steps = offset / step;
    (steps - steps.round()).abs() <= 1e-9 * steps.abs().max(1.0)
}

/// A row from JSON: each field's value, its default where it's missing or
/// can't be used, and what was wrong.
pub(super) fn read_record(
    fields: &[Field],
    row: &serde_json::Map<String, Json>,
) -> (Record, Vec<String>) {
    let mut problems: Vec<String> = row
        .keys()
        .filter(|key| !fields.iter().any(|field| field.key == **key))
        .map(|key| format!("a row has {key:?}, which isn't one of its fields"))
        .collect();
    let record = fields
        .iter()
        .filter_map(|field| {
            let value = match row.get(&field.key).map(|json| field.kind.read(json)) {
                Some(Ok(value)) => Some(value),
                Some(Err(why)) => {
                    problems.push(format!("a row's {:?} can't be used: {why}", field.key));
                    field.kind.default_value()
                }
                None => field.kind.default_value(),
            };
            value.map(|value| (field.key.clone(), value))
        })
        .collect();
    (record, problems)
}

/// A value the form can't take, in plain words, with what was typed, which
/// the field keeps showing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused {
    pub message: String,
    pub input: String,
}

/// What the form changes: one edit at a time, from the person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    Set {
        key: String,
        value: Input,
    },
    /// Sets one field of a list's row.
    SetField {
        key: String,
        row: usize,
        field: String,
        value: Input,
    },
    /// Adds a row of the fields' defaults at the end.
    AddRow {
        key: String,
    },
    RemoveRow {
        key: String,
        row: usize,
    },
    MoveRow {
        key: String,
        row: usize,
        to: usize,
    },
    /// Every setting back to its default.
    Reset,
}

/// What the form gives: a switch's state, or the text of anything else, a
/// select's being its option's value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Input {
    Bool(bool),
    Text(String),
}

/// Whether a setting shows, and whether it can change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub shown: bool,
    pub enabled: bool,
}
