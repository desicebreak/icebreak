//! Commands and settings: running them, editing them and their widgets.

use super::*;

impl PluginState {
    /// Whether an enabled plugin intercepts outgoing messages.
    ///
    /// The send path asks this before it builds a draft, so a plugin system
    /// with nothing intercepting costs one atomic load per send rather than a
    /// draft, a copy of the composer's text and a frame.
    pub fn intercepts_sends(&self) -> bool {
        self.bridge.intercepts_sends()
    }

    /// Whether anything subscribed to this kind of event, so a tap that is
    /// about to build an envelope can ask first.
    pub fn subscribes(&self, kind: EventKind) -> bool {
        self.bridge.subscribes(kind)
    }

    /// The commands the enabled plugins declare, as the composer's `/` parser
    /// reads them. Cheap enough to ask per keystroke that starts a command.
    pub fn commands(&self) -> Vec<(PluginId, CommandDecl)> {
        self.bridge.commands()
    }

    /// The same, with each plugin's own name, for the composer's list: two
    /// plugins may declare `ping`, and so may a Discord app, so a row says which
    /// plugin it would run.
    pub fn commands_named(&self) -> Vec<(PluginId, String, CommandDecl)> {
        self.bridge.commands_named()
    }

    /// Runs one command: the helper calls the plugin, and its answer comes
    /// back as [`Notice::Command`].
    pub fn run_command(
        &mut self,
        plugin: &PluginId,
        invocation: CommandInvocation,
    ) -> Result<(), String> {
        self.bridge.run_command(plugin, invocation)
    }

    /// Hands a plugin what the person did with something it drew: a menu row
    /// it added was chosen, a widget it drew was clicked or changed, or a
    /// notice of its was closed.
    ///
    /// Nothing comes back, and the plugin is not woken for it: a plugin that
    /// isn't running has drawn nothing to click.
    pub fn deliver(&mut self, input: &icebreak_plugins_ui::Input) {
        self.bridge.input(input);
    }

    /// Applies one change to a plugin's settings, stores what changed, and
    /// tells a running instance through `settings.on_change`.
    ///
    /// Answers the keys whose values changed: none for an edit the form refused,
    /// or one that changed nothing, which is what a hidden or disabled setting
    /// gets. Nothing restarts.
    pub fn set_setting(&mut self, plugin: &PluginId, edit: settings::Edit) -> Vec<String> {
        let Some(form) = self.bridge.form(plugin) else {
            return Vec::new();
        };
        self.edit_setting(plugin, form, edit)
    }

    fn edit_setting(
        &mut self,
        plugin: &PluginId,
        mut form: settings::Form,
        edit: settings::Edit,
    ) -> Vec<String> {
        // Keep refusals for the other fields until those fields change.
        form.refused = self.refused.remove(plugin).unwrap_or_default();
        let changed = form.edit(edit);
        if !form.refused.is_empty() {
            self.refused.insert(plugin.clone(), form.refused);
        }
        self.save_changes(plugin, &form.values, &changed);
        changed
    }

    fn save_changes(&mut self, plugin: &PluginId, values: &settings::Values, keys: &[String]) {
        if keys.is_empty() {
            return;
        }
        self.settings.save(plugin.as_str(), values);
        let changed = keys
            .iter()
            .filter_map(|key| Some((key.clone(), values.get(key)?.to_json())))
            .collect();
        self.bridge.settings_news(
            plugin,
            SettingsNews {
                changed,
                widget: None,
            },
        );
    }

    /// Sets a plugin's settings from another client's, as bringing it over
    /// does: each value checked by its setting's own rules ([`Form::replace`]),
    /// a number past a setting's range brought to its nearest end, the rest
    /// refused with the setting's reason. Stored once, and told to a running
    /// instance. Answers the keys set, and those refused with why.
    ///
    /// [`Form::replace`]: settings::Form::replace
    pub fn bring_settings(
        &mut self,
        plugin: &PluginId,
        values: &BTreeMap<String, Value>,
    ) -> (Vec<String>, Vec<(String, String)>) {
        if values.is_empty() {
            return (Vec::new(), Vec::new());
        }
        let Some(mut form) = self.bridge.form(plugin) else {
            return (
                Vec::new(),
                values
                    .keys()
                    .map(|key| (key.clone(), "its settings couldn't be read".to_owned()))
                    .collect(),
            );
        };
        let mut applied = Vec::new();
        let mut refused = Vec::new();
        let mut changed = Vec::new();
        for (key, value) in values {
            let tried = form.replace(key, value).or_else(|why| {
                let nearest = form
                    .schema
                    .setting(key)
                    .and_then(|setting| settings::nearest(&setting.kind, value));
                match nearest {
                    Some(nearest) => form.replace(key, &nearest),
                    None => Err(why),
                }
            });
            match tried {
                Ok(keys) => {
                    applied.push(key.clone());
                    changed.extend(keys);
                }
                Err(why) => refused.push((key.clone(), why)),
            }
        }
        self.save_changes(plugin, &form.values, &changed);
        (applied, refused)
    }

    /// A plugin writes a whole list at once. Other settings take the same
    /// edits as the page, with select values translated to option indices.
    pub fn set_own_setting(
        &mut self,
        plugin: &PluginId,
        key: &str,
        value: &Value,
    ) -> Result<(), String> {
        let mut form = self
            .bridge
            .form(plugin)
            .ok_or_else(|| format!("{plugin} has no settings"))?;
        let setting = form
            .schema
            .setting(key)
            .ok_or_else(|| format!("{plugin} declares no setting named `{key}`"))?;
        let input = match (&setting.kind, value) {
            (settings::Kind::List { .. }, _) => {
                let changed = form
                    .replace(key, value)
                    .map_err(|why| format!("`{key}` was refused: {why}"))?;
                if !changed.is_empty() {
                    self.refused.remove(plugin);
                    self.save_changes(plugin, &form.values, &changed);
                }
                return Ok(());
            }
            (settings::Kind::Widget, _) | (settings::Kind::Heading, _) => {
                return Err(format!("`{key}` holds no value"));
            }
            // A picker of several takes its ids, one a line to the form.
            (settings::Kind::Pick { multiple: true, .. }, Value::Array(ids)) => {
                let ids = ids
                    .iter()
                    .map(|id| {
                        id.as_str()
                            .ok_or_else(|| format!("`{key}` takes a list of ids"))
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                settings::Input::Text(ids.join("\n"))
            }
            (settings::Kind::Select { options, .. }, Value::String(chosen)) => {
                let index = options
                    .iter()
                    .position(|option| option.value == *chosen)
                    .ok_or_else(|| format!("`{chosen}` isn't one of `{key}`'s options"))?;
                settings::Input::Text(index.to_string())
            }
            (_, Value::Bool(on)) => settings::Input::Bool(*on),
            (_, Value::String(text)) => settings::Input::Text(text.clone()),
            (_, Value::Number(number)) => settings::Input::Text(number.to_string()),
            _ => return Err(format!("`{key}` takes a string, a number or a boolean")),
        };
        self.edit_setting(
            plugin,
            form,
            settings::Edit::Set {
                key: key.to_owned(),
                value: input,
            },
        );
        match self
            .refused
            .get(plugin)
            .and_then(|refused| refused.get(key))
        {
            Some(why) => Err(format!("`{key}` was refused: {}", why.message)),
            None => Ok(()),
        }
    }

    /// Hands the input of a widget one of its settings draws to a running
    /// instance, the way a changed value is handed to it.
    ///
    /// A widget setting holds no value of its own, so nothing is stored: what
    /// the plugin does with the input is its own business.
    pub fn setting_widget(&mut self, plugin: &PluginId, key: &str, id: &str, value: &str) {
        self.bridge.settings_news(
            plugin,
            SettingsNews {
                changed: BTreeMap::new(),
                widget: Some(WidgetInput {
                    setting: key.to_owned(),
                    id: id.to_owned(),
                    value: value.to_owned(),
                }),
            },
        );
    }
}
