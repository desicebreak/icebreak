use super::*;

impl Schema {
    /// The schema of a manifest's `settings` array, as JSON.
    pub fn parse(json: &Json) -> Result<Self, String> {
        Self::deserialize(json).map_err(|error| error.to_string())
    }

    pub fn is_empty(&self) -> bool {
        self.settings.is_empty()
    }

    pub fn setting(&self, key: &str) -> Option<&Setting> {
        self.settings.iter().find(|setting| setting.key == key)
    }

    pub fn defaults(&self) -> Values {
        Values(
            self.settings
                .iter()
                .filter_map(|setting| Some((setting.key.clone(), setting.kind.default_value()?)))
                .collect(),
        )
    }

    /// Values from `settings.toml`: each one the schema can use, and
    /// its default for the rest. What was dropped, and why, comes back to be
    /// logged.
    pub fn read(&self, json: &Json) -> (Values, Vec<String>) {
        let mut values = self.defaults();
        let Json::Object(stored) = json else {
            return (values, vec!["it isn't a JSON object".into()]);
        };
        let mut dropped = Vec::new();
        for (key, json) in stored {
            let Some(setting) = self.setting(key) else {
                dropped.push(format!("{key:?} isn't one of its settings"));
                continue;
            };
            let value = match (&setting.kind, json) {
                // A list keeps the rows it can use, each field it can.
                (
                    Kind::List {
                        fields, max_rows, ..
                    },
                    Json::Array(rows),
                ) => {
                    let mut kept = Vec::new();
                    for row in rows {
                        let Json::Object(row) = row else {
                            dropped.push(format!("a row of {key:?} isn't an object"));
                            continue;
                        };
                        if kept.len() == *max_rows {
                            dropped.push(format!("{key:?} has over {max_rows} rows"));
                            break;
                        }
                        let (record, problems) = read_record(fields, row);
                        dropped.extend(problems.into_iter().map(|why| format!("{key:?}: {why}")));
                        kept.push(record);
                    }
                    Ok(Value::List(kept))
                }
                (kind, json) => kind.read(json),
            };
            match value {
                Ok(value) => {
                    values.0.insert(key.clone(), value);
                }
                Err(why) => dropped.push(format!("{key:?} can't be used: {why}")),
            }
        }
        (values, dropped)
    }

    /// Whether each setting shows and can change, in order, given `values`.
    pub fn states(&self, values: &Values) -> Vec<State> {
        let mut states: Vec<State> = Vec::with_capacity(self.settings.len());
        for setting in &self.settings {
            let state_of = |key: &str, states: &[State]| {
                self.settings
                    .iter()
                    .position(|other| other.key == key)
                    .and_then(|index| states.get(index).copied())
                    .unwrap_or_default()
            };
            let holds = |test: &Test| test.holds(values.get(&test.setting));
            let shown = setting
                .show
                .iter()
                .all(|test| holds(test) && state_of(&test.setting, &states).shown);
            let enabled = shown
                && setting
                    .enable
                    .iter()
                    .all(|test| holds(test) && state_of(&test.setting, &states).enabled)
                && setting
                    .show
                    .iter()
                    .all(|test| state_of(&test.setting, &states).enabled);
            states.push(State { shown, enabled });
        }
        states
    }
}

impl Test {
    pub(super) fn holds(&self, value: Option<&Value>) -> bool {
        let Some(value) = value else { return false };
        match &self.check {
            Check::Is(wanted) => value == wanted,
            Check::Not(unwanted) => value != unwanted,
            Check::In(wanted) => wanted.contains(value),
            Check::Empty(empty) => {
                let is_empty = match value {
                    Value::Text(text) => text.is_empty(),
                    Value::List(rows) => rows.is_empty(),
                    Value::Many(ids) => ids.is_empty(),
                    _ => false,
                };
                is_empty == *empty
            }
        }
    }
}

/// A plugin's settings as its page shows them: the schema, the values, what
/// the form refused, and the trees widget settings draw.
///
/// The runtime keeps one per plugin. For each [`Edit`] it calls
/// [`Form::edit`]; when that names changed keys, it hands the values to
/// [`Store::save`] and gives the plugin `settings.on_change` with those
/// keys, while the plugin runs. Nothing restarts.
#[derive(Clone, Debug, Default)]
pub struct Form {
    pub schema: Arc<Schema>,
    pub values: Values,
    /// What the form refused, by [`address`], until that field changes.
    pub refused: BTreeMap<String, Refused>,
    /// What a widget setting draws, by key, once the runtime supplies it.
    pub widgets: BTreeMap<String, Arc<ui::Tree>>,
}

/// Where a refusal shows: a setting's key, or `key/row/field` for a list's
/// field.
pub fn address(key: &str, cell: Option<(usize, &str)>) -> String {
    match cell {
        None => key.to_owned(),
        Some((row, field)) => format!("{key}/{row}/{field}"),
    }
}

impl Form {
    pub fn new(schema: Arc<Schema>, values: Values) -> Self {
        Self {
            schema,
            values,
            refused: BTreeMap::new(),
            widgets: BTreeMap::new(),
        }
    }

    /// Applies an edit, and returns the keys whose values changed: none for
    /// one that changed nothing, or was refused, which [`Form::refused`]
    /// then says.
    pub fn edit(&mut self, edit: Edit) -> Vec<String> {
        if edit == Edit::Reset {
            self.refused.clear();
            let defaults = self.schema.defaults();
            let changed = defaults
                .0
                .iter()
                .filter(|(key, value)| self.values.get(key) != Some(value))
                .map(|(key, _)| key.clone())
                .collect();
            self.values = defaults;
            return changed;
        }
        let key = match &edit {
            Edit::Set { key, .. }
            | Edit::SetField { key, .. }
            | Edit::AddRow { key }
            | Edit::RemoveRow { key, .. }
            | Edit::MoveRow { key, .. } => key.clone(),
            Edit::Reset => unreachable!(),
        };
        let schema = Arc::clone(&self.schema);
        let Some(index) = schema
            .settings
            .iter()
            .position(|setting| setting.key == key)
        else {
            return Vec::new();
        };
        let setting = &schema.settings[index];
        // The form offers neither a hidden nor a disabled setting.
        if !schema.states(&self.values)[index].enabled {
            return Vec::new();
        }
        let Some(current) = self.values.get(&key).cloned() else {
            return Vec::new();
        };
        let next = match (edit, &setting.kind, current) {
            (Edit::Set { value, .. }, kind, _) => {
                let place = address(&key, None);
                match kind.parse(value) {
                    Ok(value) => {
                        self.refused.remove(&place);
                        value
                    }
                    Err(refused) => {
                        self.refused.insert(place, refused);
                        return Vec::new();
                    }
                }
            }
            (
                Edit::SetField {
                    row, field, value, ..
                },
                Kind::List { fields, .. },
                Value::List(mut rows),
            ) => {
                let (Some(spec), Some(record)) = (
                    fields.iter().find(|spec| spec.key == field),
                    rows.get_mut(row),
                ) else {
                    return Vec::new();
                };
                let place = address(&key, Some((row, &field)));
                match spec.kind.parse(value) {
                    Ok(value) => {
                        self.refused.remove(&place);
                        record.insert(field, value);
                    }
                    Err(refused) => {
                        self.refused.insert(place, refused);
                        return Vec::new();
                    }
                }
                Value::List(rows)
            }
            (
                Edit::AddRow { .. },
                Kind::List {
                    fields, max_rows, ..
                },
                Value::List(mut rows),
            ) => {
                if rows.len() >= *max_rows {
                    return Vec::new();
                }
                rows.push(
                    fields
                        .iter()
                        .filter_map(|field| Some((field.key.clone(), field.kind.default_value()?)))
                        .collect(),
                );
                Value::List(rows)
            }
            (Edit::RemoveRow { row, .. }, Kind::List { .. }, Value::List(mut rows)) => {
                if row >= rows.len() {
                    return Vec::new();
                }
                rows.remove(row);
                self.forget_rows(&key);
                Value::List(rows)
            }
            (Edit::MoveRow { row, to, .. }, Kind::List { .. }, Value::List(mut rows)) => {
                if row >= rows.len() || to >= rows.len() {
                    return Vec::new();
                }
                let moved = rows.remove(row);
                rows.insert(to, moved);
                self.forget_rows(&key);
                Value::List(rows)
            }
            _ => return Vec::new(),
        };
        if self.values.get(&key) == Some(&next) {
            return Vec::new();
        }
        self.values.0.insert(key.clone(), next);
        vec![key]
    }

    /// Sets a setting's whole value as the plugin wrote it with
    /// `settings.set`, by the setting's own rules: a list's rows as its fields
    /// take them, refused whole when one can't be used. The keys that
    /// changed; none when it was already that.
    pub fn replace(&mut self, key: &str, json: &Json) -> Result<Vec<String>, String> {
        let schema = Arc::clone(&self.schema);
        let setting = schema
            .setting(key)
            .ok_or_else(|| format!("there is no setting named `{key}`"))?;
        if matches!(setting.kind, Kind::Widget | Kind::Heading) {
            return Err(format!("`{key}` holds no value"));
        }
        let value = setting.kind.read(json)?;
        if self.values.get(key) == Some(&value) {
            return Ok(Vec::new());
        }
        self.values.0.insert(key.to_owned(), value);
        self.refused.remove(key);
        self.forget_rows(key);
        Ok(vec![key.to_owned()])
    }

    /// Drops what was refused in a list's rows, once they move.
    pub(super) fn forget_rows(&mut self, key: &str) {
        let prefix = format!("{key}/");
        self.refused.retain(|place, _| !place.starts_with(&prefix));
    }
}

/// A number brought to the nearest end of a setting's range, and to its
/// step, when it is past it: how a value from another client, whose slider
/// went further, still comes over. `None` for anything but a number setting,
/// or a value that isn't a number.
pub fn nearest(kind: &Kind, json: &Json) -> Option<Json> {
    let number = json.as_f64()?;
    match kind {
        Kind::Slider(range) | Kind::Number(range) => {
            let mut near = number;
            if let Some(min) = range.min {
                near = near.max(min);
            }
            if let Some(max) = range.max {
                near = near.min(max);
            }
            if let (Some(step), Some(base)) = (
                range.step.filter(|step| *step > 0.0),
                range.min.or(Some(0.0)),
            ) {
                near = base + ((near - base) / step).round() * step;
                if let Some(max) = range.max {
                    near = near.min(max);
                }
            }
            serde_json::Number::from_f64(near).map(Json::Number)
        }
        Kind::Integer { min, max, .. } => {
            let mut near = number.round() as i64;
            if let Some(min) = min {
                near = near.max(*min);
            }
            if let Some(max) = max {
                near = near.min(*max);
            }
            Some(Json::from(near))
        }
        _ => None,
    }
}

/// Where a plugin's values are kept: `data/<id>/settings.toml` in `folder`,
/// the plugins' folder, `<data>/plugins`.
pub fn path(folder: &Path, plugin: &str) -> PathBuf {
    folder.join("data").join(plugin).join(FILE)
}

/// A plugin's stored values, checked against its schema: the defaults for
/// a missing file, and for anything it holds that can't be used, which is
/// logged. It reads a small file; the runtime calls it on its own thread as
/// it loads a plugin, not on the interface's.
pub fn load(folder: &Path, plugin: &str, schema: &Schema) -> Values {
    let path = path(folder, plugin);
    let json = match std::fs::metadata(&path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return schema.defaults(),
        Ok(metadata) if metadata.len() > FILE_BYTES => {
            tracing::warn!(path = %path.display(), "a plugin's settings are over 1 MiB; using its defaults");
            return schema.defaults();
        }
        _ => std::fs::read_to_string(&path)
            .map_err(|error| error.to_string())
            .and_then(|text| toml::from_str::<Json>(&text).map_err(|error| error.to_string())),
    };
    match json {
        Ok(json) => {
            let (values, dropped) = schema.read(&json);
            for why in dropped {
                tracing::warn!(plugin, why, "dropped a stored plugin setting");
            }
            values
        }
        Err(error) => {
            tracing::warn!(path = %path.display(), %error, "couldn't read a plugin's settings; using its defaults");
            schema.defaults()
        }
    }
}

/// How long the store waits for edits to stop before writing.
pub const DEBOUNCE: Duration = Duration::from_millis(500);

/// The longest a change waits while edits keep coming.
pub(super) const LONGEST_WAIT: Duration = Duration::from_secs(3);

/// How long the writer thread waits for more before it ends.
pub(super) const IDLE: Duration = Duration::from_secs(30);

pub(super) enum Message {
    Save(String, Values),
    Flush(mpsc::Sender<()>),
}

/// Writes plugins' values on a thread of its own, so the interface never
/// waits on a disk: a change is written after [`DEBOUNCE`] without
/// another, only if the file would change, through a temporary file renamed
/// over it. The thread starts with the first change and ends after
/// 30 seconds of none, so an Icebreak whose settings don't change has none.
pub struct Store {
    pub(super) folder: PathBuf,
    pub(super) writer: Arc<Mutex<Option<mpsc::Sender<Message>>>>,
}
