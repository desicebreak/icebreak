use super::*;

pub(super) fn check_key(key: &str) -> Result<(), String> {
    let ok = !key.is_empty()
        && key.len() <= KEY_BYTES
        && key.starts_with(|letter: char| letter.is_ascii_lowercase())
        && key
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_');
    if ok {
        Ok(())
    } else {
        Err(format!(
            "a key is 1 to {KEY_BYTES} lowercase letters, digits and _, starting with a letter"
        ))
    }
}

pub(super) fn check_label(label: &str) -> Result<(), String> {
    if label.trim().is_empty()
        || label.chars().count() > ui::LABEL_CHARS
        || label.contains(['\n', '\r'])
    {
        return Err(format!(
            "its label must be one line of 1 to {} characters",
            ui::LABEL_CHARS
        ));
    }
    Ok(())
}

pub(super) fn check_setting(raw: RawSetting, before: &[Setting]) -> Result<Setting, String> {
    check_key(&raw.key)?;
    if before.iter().any(|setting| setting.key == raw.key) {
        return Err("another setting has this key".into());
    }
    check_label(&raw.label)?;
    let description = raw.description.clone().unwrap_or_default();
    if description.chars().count() > DESCRIPTION_CHARS {
        return Err(format!(
            "its description has over {DESCRIPTION_CHARS} characters"
        ));
    }
    let (show, enable) = match &raw.when {
        None => (Vec::new(), Vec::new()),
        Some(when) => (
            tests(when.show.as_ref(), before)?,
            tests(when.enable.as_ref(), before)?,
        ),
    };
    let key = raw.key.clone();
    let label = raw.label.clone();
    let hidden = raw.hidden.unwrap_or(false);
    let kind = check_kind(raw, true)?;
    if hidden && kind == Kind::Heading {
        return Err("a heading can't be hidden".into());
    }
    Ok(Setting {
        key,
        label,
        description,
        kind,
        show,
        enable,
        hidden,
    })
}

/// Fields a setting of `kind` may carry beyond `key`, `type`, `label`,
/// `description`, `when` and `default`.
pub(super) fn allowed(kind: &str) -> &'static [&'static str] {
    match kind {
        "string" => &[
            "max_length",
            "placeholder",
            "pattern",
            "pattern_message",
            "secret",
        ],
        "text" => &["max_length", "placeholder"],
        "person" | "channel" | "server" | "role" => &["multiple"],
        "select" => &["options"],
        "slider" | "number" | "integer" => &["min", "max", "step"],
        "list" => &["fields", "max_rows"],
        _ => &[],
    }
}

pub(super) fn check_kind(raw: RawSetting, top: bool) -> Result<Kind, String> {
    let present = [
        ("options", raw.options.is_some()),
        ("min", raw.min.is_some()),
        ("max", raw.max.is_some()),
        ("step", raw.step.is_some()),
        ("max_length", raw.max_length.is_some()),
        ("placeholder", raw.placeholder.is_some()),
        ("pattern", raw.pattern.is_some()),
        ("pattern_message", raw.pattern_message.is_some()),
        ("fields", raw.fields.is_some()),
        ("max_rows", raw.max_rows.is_some()),
        ("multiple", raw.multiple.is_some()),
        ("secret", raw.secret.is_some()),
    ];
    for (name, _) in present.iter().filter(|(_, set)| *set) {
        if !allowed(&raw.kind).contains(name) {
            return Err(format!("{name} doesn't apply to a {} setting", raw.kind));
        }
    }
    if !top && raw.when.is_some() {
        return Err("a list's field can't have when".into());
    }
    if !top && raw.hidden.is_some() {
        return Err("a list's field can't be hidden".into());
    }
    let kind = match raw.kind.as_str() {
        "bool" => Kind::Bool { default: false },
        "string" | "text" => {
            let multiline = raw.kind == "text";
            if multiline && !top {
                return Err("a list's field is one line: use string".into());
            }
            let max_chars = raw.max_length.unwrap_or(DEFAULT_TEXT_CHARS);
            if max_chars == 0 || max_chars > TEXT_CHARS {
                return Err(format!("max_length must be 1 to {TEXT_CHARS}"));
            }
            let placeholder = raw.placeholder.unwrap_or_default();
            if placeholder.chars().count() > ui::LABEL_CHARS {
                return Err(format!(
                    "placeholder has over {} characters",
                    ui::LABEL_CHARS
                ));
            }
            let pattern = match raw.pattern {
                None => None,
                Some(pattern) if pattern.len() > PATTERN_BYTES => {
                    return Err(format!("pattern has over {PATTERN_BYTES} bytes"));
                }
                // Anchored, so the whole value must match, and capped in
                // size; the regex crate runs in linear time.
                Some(pattern) => Some(
                    regex::RegexBuilder::new(&format!("^(?:{pattern})$"))
                        .size_limit(256 * 1024)
                        .build()
                        .map_err(|_| {
                            format!("pattern {pattern:?} isn't a valid regular expression")
                        })?,
                ),
            };
            let pattern_message = raw.pattern_message.unwrap_or_default();
            if pattern_message.chars().count() > DESCRIPTION_CHARS {
                return Err(format!(
                    "pattern_message has over {DESCRIPTION_CHARS} characters"
                ));
            }
            Kind::String(Text {
                default: String::new(),
                max_chars,
                placeholder,
                pattern,
                pattern_message,
                multiline,
                secret: raw.secret.unwrap_or(false),
            })
        }
        "color" | "colour" => Kind::Colour {
            default: String::new(),
        },
        "person" | "channel" | "server" | "role" => {
            let what = match raw.kind.as_str() {
                "person" => Picked::Person,
                "channel" => Picked::Channel,
                "server" => Picked::Server,
                _ => Picked::Role,
            };
            let multiple = raw.multiple.unwrap_or(false);
            if multiple && !top {
                return Err("a list's field picks one: leave out multiple".into());
            }
            Kind::Pick {
                what,
                multiple,
                default: if multiple {
                    Value::Many(Vec::new())
                } else {
                    Value::Text(String::new())
                },
            }
        }
        "heading" => {
            if !top {
                return Err("a list's field can't be a heading".into());
            }
            if raw.default.is_some() {
                return Err("a heading has no default".into());
            }
            Kind::Heading
        }
        "select" => {
            let raw_options = raw.options.ok_or("a select needs options")?;
            if raw_options.is_empty() || raw_options.len() > OPTIONS {
                return Err(format!("a select has 1 to {OPTIONS} options"));
            }
            let mut options: Vec<Choice> = Vec::new();
            for option in raw_options {
                let (value, label) = match option {
                    RawChoice::Value(value) => (value.clone(), value),
                    RawChoice::Labelled { value, label } => (value, label),
                };
                if value.is_empty() || value.len() > KEY_BYTES {
                    return Err(format!("an option's value is 1 to {KEY_BYTES} bytes"));
                }
                check_label(&label).map_err(|_| {
                    format!(
                        "option {value:?} needs a one-line label of 1 to {} characters",
                        ui::LABEL_CHARS
                    )
                })?;
                if options.iter().any(|other| other.value == value) {
                    return Err(format!("option {value:?} is there twice"));
                }
                options.push(Choice { value, label });
            }
            let default = options[0].value.clone();
            Kind::Select { options, default }
        }
        "slider" | "number" => {
            let finite = |number: Option<f64>, name: &str| match number {
                Some(number) if !number.is_finite() => Err(format!("{name} must be a number")),
                _ => Ok(number),
            };
            let (min, max, step) = (
                finite(raw.min, "min")?,
                finite(raw.max, "max")?,
                finite(raw.step, "step")?,
            );
            if let (Some(min), Some(max)) = (min, max)
                && min >= max
            {
                return Err("min must be below max".into());
            }
            if step.is_some_and(|step| step <= 0.0) {
                return Err("step must be above 0".into());
            }
            if raw.kind == "slider" {
                let (Some(low), Some(high)) = (min, max) else {
                    return Err("a slider needs min and max".into());
                };
                let step = step.unwrap_or((high - low) / 100.0);
                if (high - low) / step > SLIDER_STEPS {
                    return Err(format!("a slider has at most {SLIDER_STEPS} steps"));
                }
                Kind::Slider(Range {
                    min,
                    max,
                    step: Some(step),
                    default: low,
                })
            } else {
                let default = max.map_or(0.0_f64, |max| max.min(0.0));
                let default = min.map_or(default, |min| default.max(min));
                Kind::Number(Range {
                    min,
                    max,
                    step,
                    default,
                })
            }
        }
        "integer" => {
            let whole = |number: Option<f64>, name: &str| match number {
                Some(number) if number.fract() != 0.0 || number.abs() > 9_007_199_254_740_991.0 => {
                    Err(format!("{name} must be a whole number"))
                }
                #[allow(
                    clippy::cast_possible_truncation,
                    reason = "the setting is bounded before converting it"
                )]
                Some(number) => Ok(Some(number as i64)),
                None => Ok(None),
            };
            let (min, max, step) = (
                whole(raw.min, "min")?,
                whole(raw.max, "max")?,
                whole(raw.step, "step")?,
            );
            if let (Some(min), Some(max)) = (min, max)
                && min >= max
            {
                return Err("min must be below max".into());
            }
            if step.is_some_and(|step| step <= 0) {
                return Err("step must be above 0".into());
            }
            let default = max.map_or(0, |max| max.min(0));
            let default = min.map_or(default, |min| default.max(min));
            Kind::Integer {
                min,
                max,
                step,
                default,
            }
        }
        "list" => {
            if !top {
                return Err("a list's field can't be a list".into());
            }
            let raw_fields = raw.fields.ok_or("a list needs fields")?;
            if raw_fields.is_empty() || raw_fields.len() > FIELDS {
                return Err(format!("a list's record has 1 to {FIELDS} fields"));
            }
            let mut fields: Vec<Field> = Vec::new();
            for raw_field in raw_fields {
                let key = raw_field.key.clone();
                let field = check_field(raw_field, &fields)
                    .map_err(|why| format!("field {key:?}: {why}"))?;
                fields.push(field);
            }
            let max_rows = raw.max_rows.unwrap_or(DEFAULT_ROWS);
            if max_rows == 0 || max_rows > ROWS {
                return Err(format!("max_rows must be 1 to {ROWS}"));
            }
            Kind::List {
                fields,
                max_rows,
                default: Vec::new(),
            }
        }
        "widget" => {
            if !top {
                return Err("a list's field can't be a widget".into());
            }
            if raw.default.is_some() {
                return Err("a widget setting has no default".into());
            }
            Kind::Widget
        }
        other => {
            return Err(format!(
                "its type, {other:?}, isn't bool, string, text, select, slider, number, integer, color, person, channel, server, role, list, heading or widget"
            ));
        }
    };
    if !top && matches!(kind, Kind::Slider(_)) {
        return Err("a list's field can't be a slider".into());
    }
    let kind = match raw.default {
        None => kind,
        Some(json) => {
            let default = kind
                .read(&json)
                .map_err(|why| format!("its default can't be used: {why}"))?;
            kind.with_default(default)
        }
    };
    // A default left out must suit the rules too, as 0 may not.
    if let Some(default) = kind.default_value() {
        kind.check(default).map_err(|refused| {
            format!("it needs a default its own rules take: {}", refused.message)
        })?;
    }
    Ok(kind)
}

pub(super) fn check_field(raw: RawSetting, before: &[Field]) -> Result<Field, String> {
    check_key(&raw.key)?;
    if before.iter().any(|field| field.key == raw.key) {
        return Err("another field has this key".into());
    }
    check_label(&raw.label)?;
    if raw.description.is_some() {
        return Err("a list's field has no description".into());
    }
    let key = raw.key.clone();
    let label = raw.label.clone();
    Ok(Field {
        key,
        label,
        kind: check_kind(raw, false)?,
    })
}

pub(super) fn tests(raw: Option<&RawTests>, before: &[Setting]) -> Result<Vec<Test>, String> {
    let raw: Vec<&RawTest> = match raw {
        None => return Ok(Vec::new()),
        Some(RawTests::One(test)) => vec![test],
        Some(RawTests::All(tests)) => tests.iter().collect(),
    };
    if raw.is_empty() || raw.len() > TESTS {
        return Err(format!("when has 1 to {TESTS} tests"));
    }
    raw.into_iter()
        .map(|test| check_test(test, before))
        .collect()
}

pub(super) fn check_test(raw: &RawTest, before: &[Setting]) -> Result<Test, String> {
    let Some(target) = before.iter().find(|setting| setting.key == raw.setting) else {
        return Err(format!(
            "when names {:?}, which isn't a setting declared before it",
            raw.setting
        ));
    };
    let given = [
        raw.is.is_some(),
        raw.not.is_some(),
        raw.any.is_some(),
        raw.empty.is_some(),
    ];
    if given.iter().filter(|given| **given).count() != 1 {
        return Err("a test has exactly one of is, not, in and empty".into());
    }
    let compare = |json: &Json| -> Result<Value, String> {
        match target.kind {
            Kind::List { .. }
            | Kind::Widget
            | Kind::Heading
            | Kind::Pick { multiple: true, .. } => {
                Err(format!("{:?} can only be tested with empty", raw.setting))
            }
            _ => target.kind.read(json).map_err(|why| {
                format!(
                    "when compares {:?} with a value it can't hold: {why}",
                    raw.setting
                )
            }),
        }
    };
    let check = if let Some(json) = &raw.is {
        Check::Is(compare(json)?)
    } else if let Some(json) = &raw.not {
        Check::Not(compare(json)?)
    } else if let Some(values) = &raw.any {
        if values.is_empty() || values.len() > OPTIONS {
            return Err(format!("in has 1 to {OPTIONS} values"));
        }
        Check::In(values.iter().map(compare).collect::<Result<_, _>>()?)
    } else {
        if !matches!(
            target.kind,
            Kind::String(_) | Kind::List { .. } | Kind::Colour { .. } | Kind::Pick { .. }
        ) {
            return Err(format!(
                "empty tests a string, a colour, a picker or a list, and {:?} is neither",
                raw.setting
            ));
        }
        Check::Empty(raw.empty.unwrap_or(true))
    };
    Ok(Test {
        setting: raw.setting.clone(),
        check,
    })
}
