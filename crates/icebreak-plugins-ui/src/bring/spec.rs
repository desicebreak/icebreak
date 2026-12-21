use super::*;

/// Plugins Vencord and Equicord keep for themselves: required parts, their
/// own settings page and helpers, which no person turned on.
pub(super) fn internal(name: &str) -> bool {
    const PARTS: [&str; 14] = [
        "Settings",
        "NoTrack",
        "CrashHandler",
        "SupportHelper",
        "WebContextMenus",
        "WebKeybinds",
        "WebScreenShareFixes",
        "DisableDeepLinks",
        "EquicordHelper",
        "EquicordSettings",
        "VencordToolbox",
        "EquicordToolbox",
        "VesktopSettings",
        "_core",
    ];
    name.ends_with("API") || name.ends_with("Api") || PARTS.contains(&name)
}

/// Vencord's (and Equicord's) `settings.json`: its plugins, and how many it
/// keeps for itself.
pub fn read_vencord(text: &str) -> Result<(Vec<Their>, usize), String> {
    let json: Json = serde_json::from_str(text)
        .map_err(|error| format!("its settings.json isn't JSON: {error}"))?;
    let Some(plugins) = json.get("plugins").and_then(Json::as_object) else {
        return Err("its settings.json has no plugins".into());
    };
    let mut out = Vec::with_capacity(plugins.len());
    let mut skipped = 0;
    for (name, saved) in plugins {
        if internal(name) {
            skipped += 1;
            continue;
        }
        let Some(saved) = saved.as_object() else {
            continue;
        };
        let enabled = saved
            .get("enabled")
            .and_then(Json::as_bool)
            .unwrap_or(false);
        let settings: Map<String, Json> = saved
            .iter()
            .filter(|(key, _)| key.as_str() != "enabled")
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        out.push(Their {
            name: name.clone(),
            enabled,
            settings: Json::Object(settings),
        });
    }
    out.sort_by_key(|plugin| plugin.name.to_lowercase());
    Ok((out, skipped))
}

/// A BetterDiscord plugin's `@name`, from its `/** */` header, as
/// BetterDiscord's `parseJsDoc` reads it: `None` without a header.
pub fn better_discord_name(text: &str) -> Option<String> {
    let first_line = text.lines().next()?;
    if !first_line.contains("/**") {
        return None;
    }
    let block = text.split_once("/**")?.1.split("*/").next()?;
    for line in block.lines() {
        let line = line.trim_start().trim_start_matches('*').trim_start();
        if let Some(rest) = line.strip_prefix("@name")
            && rest.starts_with([' ', '\t'])
        {
            let name = rest.trim();
            if !name.is_empty() {
                return Some(name.to_owned());
            }
        }
    }
    None
}

/// A BetterDiscord folder's plugins: each `plugins/*.plugin.js` by its
/// header's name, on when any release channel's `plugins.json` says so, with
/// its `<Name>.config.json` as its settings.
pub fn read_better_discord(folder: &Path) -> Result<Vec<Their>, String> {
    let plugins_folder = folder.join("plugins");
    let entries = std::fs::read_dir(&plugins_folder)
        .map_err(|error| format!("{}: {error}", plugins_folder.display()))?;
    // Which are on: every channel's file (stable, canary, ptb), any one
    // saying on.
    let mut on: BTreeSet<String> = BTreeSet::new();
    let mut known: BTreeSet<String> = BTreeSet::new();
    if let Ok(channels) = std::fs::read_dir(folder.join("data")) {
        for channel in channels.flatten() {
            let file = channel.path().join("plugins.json");
            let Ok(text) = read_text(&file) else {
                continue;
            };
            let Ok(Json::Object(state)) = serde_json::from_str::<Json>(&text) else {
                continue;
            };
            for (id, enabled) in state {
                known.insert(id.clone());
                if enabled.as_bool() == Some(true) {
                    on.insert(id);
                }
            }
        }
    }
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let file_name = entry.file_name().to_string_lossy().into_owned();
        let Some(stem) = file_name.strip_suffix(".plugin.js") else {
            continue;
        };
        let header = read_head(&entry.path());
        let name = header
            .as_deref()
            .and_then(better_discord_name)
            .unwrap_or_else(|| stem.to_owned());
        // BetterDiscord's id is the name, or the file's name without one.
        let id = if header.as_deref().and_then(better_discord_name).is_some() {
            name.clone()
        } else {
            file_name.clone()
        };
        let config = plugins_folder.join(format!("{name}.config.json"));
        let settings = read_text(&config)
            .ok()
            .and_then(|text| serde_json::from_str::<Json>(&text).ok())
            .filter(Json::is_object)
            .unwrap_or_else(|| Json::Object(Map::new()));
        let _ = &known;
        out.push(Their {
            enabled: on.contains(&id),
            name,
            settings,
        });
    }
    out.sort_by_key(|plugin| plugin.name.to_lowercase());
    Ok(out)
}

pub(super) fn read_head(file: &Path) -> Option<String> {
    use std::io::Read;
    let mut bytes = Vec::with_capacity(HEADER_BYTES);
    std::fs::File::open(file)
        .ok()?
        .take(HEADER_BYTES as u64)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// A name as matching compares it: lowercase letters and digits only, so
/// `Silent Typing`, `silent-typing` and `SilentTyping` are one name.
pub fn key(name: &str) -> String {
    name.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|character| character.to_ascii_lowercase())
        .collect()
}

/// What a port says about bringing it over: the names clients store it
/// under, and how a client's settings become its own (`import` in its
/// `port.json`, copied into its registry entry).
#[derive(Clone, Debug, Default)]
pub struct Spec {
    pub names: BTreeMap<Family, Vec<String>>,
    pub settings: BTreeMap<Family, Vec<(String, Rule)>>,
    /// The JSON it was read from, which is what two specs compare by.
    pub(super) raw: String,
}

impl PartialEq for Spec {
    fn eq(&self, other: &Self) -> bool {
        self.raw == other.raw
    }
}

impl Eq for Spec {}

/// How one of their settings becomes one of ours.
#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub to: String,
    pub how: How,
}

#[derive(Clone, Debug, PartialEq)]
pub enum How {
    /// The value as it is.
    Same,
    /// Their value, as text, to ours; a value not listed is dropped.
    Map(BTreeMap<String, Json>),
    /// A number `0xRRGGBB`, or CSS text, to `#rrggbb`.
    Colour,
    /// An array, or text split on commas and new lines; each item a row of
    /// `field` when named.
    List {
        field: Option<String>,
        /// Put before each item: `discord:` makes a bare server id the id a
        /// server picker holds.
        prefix: String,
    },
    Not,
    Scale {
        factor: f64,
        add: f64,
    },
    /// Text holding a number, to the number.
    Number,
    /// An array to one text, joined `with`.
    Join {
        with: String,
    },
    /// An array of their rows to ours: each row's fields renamed by
    /// `fields` (theirs to ours), the rest left out.
    Rows {
        fields: BTreeMap<String, String>,
    },
    /// Text with parts swapped (`{{USER}}` to `{user}`), in the order given.
    Replace(Vec<(String, String)>),
}

impl Spec {
    /// Reads an `import` object. A rule this Icebreak doesn't know is left out
    /// rather than the whole map refused: a port's listing never fails on it.
    pub fn parse(json: &Json) -> Result<Spec, String> {
        let object = json.as_object().ok_or("`import` isn't an object")?;
        let mut spec = Spec {
            raw: json.to_string(),
            ..Spec::default()
        };
        if let Some(names) = object.get("names").and_then(Json::as_object) {
            for (family, list) in names {
                let Some(family) = Family::of_mod(family) else {
                    continue;
                };
                let names = match list {
                    Json::String(one) => vec![one.clone()],
                    Json::Array(many) => many
                        .iter()
                        .filter_map(|name| name.as_str().map(str::to_owned))
                        .collect(),
                    _ => continue,
                };
                spec.names.entry(family).or_default().extend(names);
            }
        }
        let Some(settings) = object.get("settings").and_then(Json::as_object) else {
            return Ok(spec);
        };
        let mut references: Vec<(Family, Family)> = Vec::new();
        for (family_name, map) in settings {
            let Some(family) = Family::of_mod(family_name) else {
                continue;
            };
            match map {
                Json::String(other) => {
                    if let Some(other) = Family::of_mod(other) {
                        references.push((family, other));
                    }
                }
                Json::Object(rules) => {
                    let parsed = rules
                        .iter()
                        .filter_map(|(theirs, rule)| Some((theirs.clone(), Rule::parse(rule)?)))
                        .collect();
                    spec.settings.insert(family, parsed);
                }
                _ => {}
            }
        }
        for (family, other) in references {
            if let Some(rules) = spec.settings.get(&other).cloned() {
                spec.settings.entry(family).or_insert(rules);
            }
        }
        Ok(spec)
    }

    /// The names a client of `family` may keep this plugin under.
    pub fn names_for(&self, family: Family) -> impl Iterator<Item = &str> {
        self.names
            .get(&family)
            .into_iter()
            .flatten()
            .map(String::as_str)
    }

    /// The rules for a client of `family`: its own, and Equicord falls back
    /// to Vencord's, whose plugins it carries with the same keys.
    pub fn rules_for(&self, family: Family) -> &[(String, Rule)] {
        let rules = self.settings.get(&family).or(match family {
            Family::Equicord => self.settings.get(&Family::Vencord),
            Family::Vencord => self.settings.get(&Family::Equicord),
            Family::BetterDiscord => None,
        });
        rules.map(Vec::as_slice).unwrap_or_default()
    }
}

impl Rule {
    pub(super) fn parse(json: &Json) -> Option<Rule> {
        if let Some(to) = json.as_str() {
            return Some(Rule {
                to: to.to_owned(),
                how: How::Same,
            });
        }
        let object = json.as_object()?;
        let to = object.get("to")?.as_str()?.to_owned();
        let how = match object.get("how").and_then(Json::as_str).unwrap_or("same") {
            "same" => How::Same,
            "map" => How::Map(
                object
                    .get("map")?
                    .as_object()?
                    .iter()
                    .map(|(from, to)| (from.clone(), to.clone()))
                    .collect(),
            ),
            "colour" | "color" => How::Colour,
            "list" => How::List {
                field: object
                    .get("field")
                    .and_then(Json::as_str)
                    .map(str::to_owned),
                prefix: object
                    .get("prefix")
                    .and_then(Json::as_str)
                    .unwrap_or_default()
                    .to_owned(),
            },
            "not" => How::Not,
            "scale" => How::Scale {
                factor: object.get("factor").and_then(Json::as_f64).unwrap_or(1.0),
                add: object.get("add").and_then(Json::as_f64).unwrap_or(0.0),
            },
            "number" => How::Number,
            "rows" => How::Rows {
                fields: object
                    .get("fields")?
                    .as_object()?
                    .iter()
                    .filter_map(|(theirs, ours)| Some((theirs.clone(), ours.as_str()?.to_owned())))
                    .collect(),
            },
            "replace" => How::Replace(
                object
                    .get("replace")?
                    .as_object()?
                    .iter()
                    .filter_map(|(from, to)| Some((from.clone(), to.as_str()?.to_owned())))
                    .collect(),
            ),
            "join" => How::Join {
                with: object
                    .get("with")
                    .and_then(Json::as_str)
                    .unwrap_or(", ")
                    .to_owned(),
            },
            _ => return None,
        };
        Some(Rule { to, how })
    }

    /// Their value as ours, or `None` when it can't become one.
    pub fn apply(&self, value: &Json) -> Option<Json> {
        match &self.how {
            How::Same => (!value.is_null()).then(|| value.clone()),
            How::Map(map) => map.get(&text_of(value)?).cloned(),
            How::Colour => colour(value).map(Json::String),
            How::List { field, prefix } => {
                let items: Vec<Json> = match value {
                    Json::Array(items) => items.clone(),
                    Json::String(text) => text
                        .split([',', '\n'])
                        .map(str::trim)
                        .filter(|item| !item.is_empty())
                        .map(|item| Json::String(item.to_owned()))
                        .collect(),
                    _ => return None,
                };
                let items: Vec<Json> = if prefix.is_empty() {
                    items
                } else {
                    items
                        .iter()
                        .map(|item| Some(Json::String(format!("{prefix}{}", text_of(item)?))))
                        .collect::<Option<_>>()?
                };
                Some(Json::Array(match field {
                    Some(field) => items
                        .into_iter()
                        .map(|item| {
                            let mut row = Map::new();
                            row.insert(field.clone(), item);
                            Json::Object(row)
                        })
                        .collect(),
                    None => items,
                }))
            }
            How::Not => Some(Json::Bool(!value.as_bool()?)),
            How::Scale { factor, add } => {
                let number = value
                    .as_f64()
                    .or_else(|| value.as_str()?.trim().parse().ok())?;
                // 0.35 * 100 is 35.00000000000001: a setting's step wants 35.
                let scaled = ((number * factor + add) * 1e9).round() / 1e9;
                serde_json::Number::from_f64(scaled).map(Json::Number)
            }
            How::Number => match value {
                Json::Number(_) => Some(value.clone()),
                Json::String(text) => text
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .and_then(serde_json::Number::from_f64)
                    .map(Json::Number),
                _ => None,
            },
            How::Rows { fields } => Some(Json::Array(
                value
                    .as_array()?
                    .iter()
                    .filter_map(|row| {
                        let row = row.as_object()?;
                        let ours: Map<String, Json> = fields
                            .iter()
                            .filter_map(|(theirs, ours)| {
                                Some((ours.clone(), row.get(theirs)?.clone()))
                            })
                            .collect();
                        (!ours.is_empty()).then_some(Json::Object(ours))
                    })
                    .collect(),
            )),
            How::Replace(swaps) => {
                let mut text = value.as_str()?.to_owned();
                for (from, to) in swaps {
                    text = text.replace(from.as_str(), to);
                }
                Some(Json::String(text))
            }
            How::Join { with } => {
                let parts: Option<Vec<String>> = value.as_array()?.iter().map(text_of).collect();
                Some(Json::String(parts?.join(with)))
            }
        }
    }
}
