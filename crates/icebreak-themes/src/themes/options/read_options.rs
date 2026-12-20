use super::*;

/// Reads `options`, with `sets` the named changes they may use. `layers` are
/// the keys a path may start with.
pub fn read_options(
    options: Option<&Value>,
    sets: Option<&Value>,
    layers: &[&str],
) -> Result<Vec<ThemeOption>, Error> {
    let fail = |text: String| Err(Error(text));
    let mut named: BTreeMap<String, Overrides> = BTreeMap::new();
    match sets {
        None => {}
        Some(Value::Object(sets)) => {
            for (name, changes) in sets {
                let at = format!("sets.{name}");
                let Value::Object(changes) = changes else {
                    return fail(format!(
                        "\"{at}\" is an object of fields and the values they take"
                    ));
                };
                named.insert(name.clone(), read_changes(changes, &at, layers)?);
            }
        }
        Some(_) => {
            return fail("\"sets\" is an object of named changes".into());
        }
    }
    let Some(options) = options else {
        return Ok(Vec::new());
    };
    let Value::Array(items) = options else {
        return fail("\"options\" is a list".into());
    };
    if items.len() > MAX_OPTIONS {
        return fail(format!("\"options\" lists at most {MAX_OPTIONS}"));
    }
    let mut read: Vec<ThemeOption> = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let at = format!("options[{index}]");
        let Value::Object(fields) = item else {
            return fail(format!("\"{at}\" is an object"));
        };
        let text = |key: &str| fields.get(key).and_then(Value::as_str);
        let id = text("id").ok_or_else(|| Error(format!("\"{at}\" needs an \"id\"")))?;
        if !word(id) {
            return fail(format!(
                "\"{at}.id\" is 1 to 32 lowercase letters, digits and dashes"
            ));
        }
        if read.iter().any(|option| option.id == id) {
            return fail(format!("two options have the id \"{id}\""));
        }
        let at = format!("options.{id}");
        let label = text("label").ok_or_else(|| Error(format!("\"{at}\" needs a \"label\"")))?;
        if label.trim().is_empty() || label.chars().count() > 40 {
            return fail(format!("\"{at}.label\" is 1 to 40 characters"));
        }
        super::super::package::plain(&format!("{at}.label"), label)?;
        let description = text("description").unwrap_or_default();
        if description.chars().count() > 160 {
            return fail(format!("\"{at}.description\" is at most 160 characters"));
        }
        super::super::package::plain(&format!("{at}.description"), description)?;
        let changes = |key: &str| -> Result<Overrides, Error> {
            match fields.get(key) {
                None => Ok(Vec::new()),
                Some(value) => resolve_changes(value, &format!("{at}.{key}"), &named, layers),
            }
        };
        let kind = match text("kind") {
            Some("toggle") => {
                let default = match fields.get("default") {
                    None => true,
                    Some(Value::Bool(default)) => *default,
                    Some(_) => return fail(format!("\"{at}.default\" is true or false")),
                };
                let (on, off) = (changes("on")?, changes("off")?);
                if on.is_empty() && off.is_empty() {
                    return fail(format!(
                        "\"{at}\" changes nothing: give it \"on\" or \"off\""
                    ));
                }
                Kind::Toggle { default, on, off }
            }
            Some("choice") => {
                let Some(Value::Array(list)) = fields.get("choices") else {
                    return fail(format!("\"{at}\" needs \"choices\", a list"));
                };
                if list.len() < 2 || list.len() > MAX_CHOICES {
                    return fail(format!("\"{at}.choices\" lists 2 to {MAX_CHOICES}"));
                }
                let mut choices: Vec<Choice> = Vec::new();
                for (number, choice) in list.iter().enumerate() {
                    let here = format!("{at}.choices[{number}]");
                    let Value::Object(choice) = choice else {
                        return fail(format!("\"{here}\" is an object"));
                    };
                    let value = choice
                        .get("value")
                        .and_then(Value::as_str)
                        .filter(|value| word(value))
                        .ok_or_else(|| {
                            Error(format!(
                                "\"{here}.value\" is 1 to 32 lowercase letters, digits and dashes"
                            ))
                        })?;
                    if choices.iter().any(|known| known.value == value) {
                        return fail(format!("\"{at}\" has two choices \"{value}\""));
                    }
                    let label = choice
                        .get("label")
                        .and_then(Value::as_str)
                        .filter(|label| !label.trim().is_empty() && label.chars().count() <= 24)
                        .ok_or_else(|| Error(format!("\"{here}.label\" is 1 to 24 characters")))?;
                    super::super::package::plain(&format!("{here}.label"), label)?;
                    let set = match choice.get("set") {
                        None => Vec::new(),
                        Some(set) => resolve_changes(set, &format!("{here}.set"), &named, layers)?,
                    };
                    choices.push(Choice {
                        value: value.to_owned(),
                        label: label.to_owned(),
                        set,
                    });
                }
                let default = match fields.get("default") {
                    None => 0,
                    Some(default) => default
                        .as_str()
                        .and_then(|default| {
                            choices.iter().position(|choice| choice.value == default)
                        })
                        .ok_or_else(|| {
                            Error(format!("\"{at}.default\" names one of its choices' values"))
                        })?,
                };
                Kind::Choice { default, choices }
            }
            Some("slider") => {
                let number = |key: &str| {
                    fields
                        .get(key)
                        .and_then(Value::as_f64)
                        .filter(|value| value.is_finite())
                        .ok_or_else(|| Error(format!("\"{at}\" needs \"{key}\", a number")))
                };
                let (min, max) = (number("min")?, number("max")?);
                let step = match fields.get("step") {
                    None => (max - min) / 100.0,
                    Some(_) => number("step")?,
                };
                if min >= max || step <= 0.0 || (max - min) / step > MAX_STEPS {
                    return fail(format!(
                        "\"{at}\" needs \"min\" under \"max\" and at most {MAX_STEPS} steps between"
                    ));
                }
                let default = match fields.get("default") {
                    None => min,
                    Some(_) => number("default")?,
                };
                if default < min || default > max {
                    return fail(format!("\"{at}.default\" is between \"min\" and \"max\""));
                }
                let paths: Vec<String> = match fields.get("paths") {
                    Some(Value::Array(paths)) => paths
                        .iter()
                        .map(|path| path.as_str().map(str::to_owned))
                        .collect::<Option<_>>()
                        .ok_or_else(|| Error(format!("\"{at}.paths\" is a list of fields")))?,
                    Some(Value::String(path)) => vec![path.clone()],
                    _ => return fail(format!("\"{at}\" needs \"paths\", the fields it sets")),
                };
                if paths.is_empty() || paths.len() > 8 {
                    return fail(format!("\"{at}.paths\" lists 1 to 8 fields"));
                }
                for path in &paths {
                    check_path(path, &format!("{at}.paths"), layers)?;
                }
                Kind::Slider {
                    default,
                    min,
                    max,
                    step,
                    paths,
                }
            }
            Some("hue") => {
                let default = match fields.get("default") {
                    None => 0.0,
                    Some(value) => value
                        .as_f64()
                        .filter(|hue| (0.0..=360.0).contains(hue))
                        .ok_or_else(|| Error(format!("\"{at}.default\" is 0 to 360 degrees")))?,
                };
                let Some(Value::Object(list)) = fields.get("colours") else {
                    return fail(format!(
                        "\"{at}\" needs \"colours\": each colour it makes, by name or path"
                    ));
                };
                if list.is_empty() || list.len() > 96 {
                    return fail(format!("\"{at}.colours\" makes 1 to 96 colours"));
                }
                let mut colours = Vec::new();
                for (key, made) in list {
                    let here = format!("{at}.colours.{key}");
                    // A bare name is a colour token; anything else a path.
                    let path = if key.contains('.') {
                        key.clone()
                    } else {
                        format!("colours.{key}")
                    };
                    check_path(&path, &here, layers)?;
                    let number = |name: &str, range: (f64, f64), stock: Option<f64>| match made
                        .get(name)
                        .and_then(Value::as_f64)
                        .or(stock)
                    {
                        Some(value) if (range.0..=range.1).contains(&value) => Ok(value),
                        _ => Err(Error(format!(
                            "\"{here}.{name}\" is a number from {} to {}",
                            range.0, range.1
                        ))),
                    };
                    colours.push(HueColour {
                        path,
                        lightness: number("l", (0.0, 1.0), None)?,
                        chroma: number("c", (0.0, 0.37), None)?,
                        alpha: number("alpha", (0.0, 1.0), Some(1.0))?,
                    });
                }
                Kind::Hue { default, colours }
            }
            _ => {
                return fail(format!(
                    "\"{at}.kind\" is \"toggle\", \"choice\", \"slider\" or \"hue\""
                ));
            }
        };
        let when = match fields.get("when") {
            None => None,
            Some(Value::Object(when)) if when.len() == 1 => {
                let (other, wanted) = when.iter().next().expect("one");
                let Some(known) = read.iter().find(|option| option.id == *other) else {
                    return fail(format!(
                        "\"{at}.when\" names \"{other}\", which has to be an option listed before it"
                    ));
                };
                let fits = match &known.kind {
                    Kind::Toggle { .. } => wanted.is_boolean(),
                    Kind::Choice { choices, .. } => wanted
                        .as_str()
                        .is_some_and(|value| choices.iter().any(|choice| choice.value == value)),
                    _ => false,
                };
                if !fits {
                    return fail(format!(
                        "\"{at}.when\" needs one of \"{other}\"'s choices, or true or false for a switch"
                    ));
                }
                Some((other.clone(), wanted.clone()))
            }
            Some(_) => {
                return fail(format!(
                    "\"{at}.when\" is one option's id and the value it has to have"
                ));
            }
        };
        read.push(ThemeOption {
            id: id.to_owned(),
            label: label.to_owned(),
            description: description.to_owned(),
            kind,
            when,
        });
    }
    Ok(read)
}

/// An id or a choice's value: 1 to 32 of `a-z`, `0-9` and `-`.
pub(super) fn word(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 32
        && text
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// An option's `on`, `off` or a choice's `set`: the fields it changes, the
/// name of a set, or a list of either.
pub(super) fn resolve_changes(
    value: &Value,
    at: &str,
    named: &BTreeMap<String, Overrides>,
    layers: &[&str],
) -> Result<Overrides, Error> {
    match value {
        Value::Object(changes) => read_changes(changes, at, layers),
        Value::String(name) => named.get(name).cloned().ok_or_else(|| {
            Error(format!(
                "\"{at}\" names the set \"{name}\", which \"sets\" doesn't have"
            ))
        }),
        Value::Array(items) => {
            let mut all = Vec::new();
            for (index, item) in items.iter().enumerate() {
                all.extend(resolve_changes(
                    item,
                    &format!("{at}[{index}]"),
                    named,
                    layers,
                )?);
            }
            Ok(all)
        }
        _ => Err(Error(format!(
            "\"{at}\" is an object of fields and values, a set's name, or a list of them"
        ))),
    }
}

pub(super) fn read_changes(
    changes: &Map<String, Value>,
    at: &str,
    layers: &[&str],
) -> Result<Overrides, Error> {
    let mut read = Vec::new();
    for (path, value) in changes {
        if path == "unset" {
            match value {
                Value::String(target) => {
                    check_path(target, at, layers)?;
                    read.push((target.clone(), Value::Null));
                }
                Value::Array(targets) => {
                    for target in targets {
                        let Some(target) = target.as_str() else {
                            return Err(Error(format!("\"{at}.unset\" lists paths as text")));
                        };
                        check_path(target, at, layers)?;
                        read.push((target.to_owned(), Value::Null));
                    }
                }
                _ => {
                    return Err(Error(format!(
                        "\"{at}.unset\" is a path or a list of paths"
                    )));
                }
            }
            continue;
        }
        check_path(path, at, layers)?;
        read.push((path.clone(), value.clone()));
    }
    Ok(read)
}

/// A path starts at a layer (`art`, `layout`, …), or at `variants.dark.` or
/// `variants.light.` and then a layer, and has no empty step.
pub(super) fn check_path(path: &str, at: &str, layers: &[&str]) -> Result<(), Error> {
    let steps: Vec<&str> = path.split('.').collect();
    let layer = match steps.as_slice() {
        ["variants", "dark" | "light", layer, ..] => *layer,
        [layer, ..] => *layer,
        [] => "",
    };
    if steps.iter().any(|step| step.is_empty()) || !layers.contains(&layer) {
        return Err(Error(format!(
            "\"{at}\" changes \"{path}\": a path starts at one of the theme's layers ({})",
            layers.join(", ")
        )));
    }
    Ok(())
}

/// Applies `overrides` to a theme's JSON: `shared` the layers at its top
/// level, `variants` each variant's object. A path under `variants.<mode>.`
/// changes only that variant; any other changes the field wherever the
/// theme has the field's parent, at the top level and in each variant, and
/// is made at the top level when neither has it. `null` takes a field away,
/// or every item of a list it names. Fails naming a path that takes away
/// something the theme doesn't have.
pub fn apply(
    overrides: &Overrides,
    shared: &mut Value,
    variants: &mut [(&str, Option<&mut Value>)],
) -> Result<(), Error> {
    for (path, value) in overrides {
        let steps: Vec<&str> = path.split('.').collect();
        if let ["variants", mode, rest @ ..] = steps.as_slice() {
            // Another variant's change is no business of this one.
            let Some((_, target)) = variants.iter_mut().find(|(name, _)| name == mode) else {
                continue;
            };
            let applied = target
                .as_deref_mut()
                .is_some_and(|target| set(target, rest, value, true));
            if !applied && value.is_null() {
                return Err(missing(path));
            }
            continue;
        }
        let mut applied = set(shared, &steps, value, false);
        for (_, variant) in variants.iter_mut() {
            if let Some(variant) = variant.as_deref_mut() {
                applied |= set(variant, &steps, value, false);
            }
        }
        if !applied {
            if value.is_null() {
                return Err(missing(path));
            }
            set(shared, &steps, value, true);
        }
    }
    Ok(())
}

pub(super) fn missing(path: &str) -> Error {
    Error(format!(
        "an option takes away \"{path}\", which the theme doesn't have"
    ))
}

/// The keys an item of a list is found by: `art.overlays.grain` is the
/// overlay whose `kind` is `grain`.
pub(super) const ITEM_KEYS: [&str; 6] = ["id", "kind", "preset", "name", "slot", "effect"];

/// Sets the field at `steps` under `node`, or takes it away for `null`.
/// Without `create`, only where the field's parent is already there. A key
/// with a dot in it, such as `effects.channel.name`'s, is found as written.
pub(super) fn set(node: &mut Value, steps: &[&str], value: &Value, create: bool) -> bool {
    let Some((first, rest)) = steps.split_first() else {
        return false;
    };
    match node {
        Value::Object(map) => {
            for take in 1..=steps.len() {
                let key = steps[..take].join(".");
                if !map.contains_key(&key) {
                    continue;
                }
                let rest = &steps[take..];
                if rest.is_empty() {
                    if value.is_null() {
                        map.remove(&key);
                    } else {
                        map.insert(key, value.clone());
                    }
                    return true;
                }
                if set(map.get_mut(&key).expect("checked"), rest, value, create) {
                    return true;
                }
            }
            if value.is_null() {
                return false;
            }
            if rest.is_empty() {
                map.insert((*first).to_owned(), value.clone());
                return true;
            }
            if create {
                let mut made = value.clone();
                for step in rest.iter().rev() {
                    let mut object = Map::new();
                    object.insert((*step).to_owned(), made);
                    made = Value::Object(object);
                }
                map.insert((*first).to_owned(), made);
                return true;
            }
            false
        }
        Value::Array(items) => {
            let matches = |index: usize, item: &Value| {
                first.parse::<usize>().is_ok_and(|wanted| wanted == index)
                    || ITEM_KEYS
                        .iter()
                        .any(|key| item.get(key).and_then(Value::as_str) == Some(first))
                    || item.as_str() == Some(first)
            };
            if rest.is_empty() {
                let before = items.len();
                if value.is_null() {
                    let mut index = 0;
                    items.retain(|item| {
                        let keep = !matches(index, item);
                        index += 1;
                        keep
                    });
                    return items.len() != before;
                }
                let mut applied = false;
                for (index, item) in items.iter_mut().enumerate() {
                    if matches(index, item) {
                        *item = value.clone();
                        applied = true;
                    }
                }
                return applied;
            }
            let mut applied = false;
            for (index, item) in items.iter_mut().enumerate() {
                if matches(index, item) {
                    applied |= set(item, rest, value, false);
                }
            }
            applied
        }
        _ => false,
    }
}
